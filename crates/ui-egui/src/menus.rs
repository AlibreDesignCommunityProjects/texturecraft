//! The menu bar and global shortcuts. The menu catalog follows the menu layout of a standard
//! texture-painting workflow, with stable ids; an item is live when the engine (or the shell, for `ui.*` ids) implements
//! its id. The same catalog drives `docs/parity.md`.

use egui::{Key, Modifiers, class::HasClasses as _};
use serde_json::{Value, json};
use texturecraft_engine::Tool;

use crate::TextureCraftApp;
use crate::i18n::tr;
use crate::state::{Mode, ViewLayout};
use crate::theme::Tokens;
use crate::toolbar::{MAX_BRUSH_SIZE, MIN_BRUSH_SIZE};

#[cfg(any(target_os = "macos", test))]
pub(crate) mod native;

/// One menu entry. `label == "-"` is a separator; `sub` names a submenu group.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub menu: &'static str,
    pub sub: Option<&'static str>,
    pub label: &'static str,
    pub id: &'static str,
    pub shortcut: Option<&'static str>,
}

const fn it(menu: &'static str, label: &'static str, id: &'static str, shortcut: Option<&'static str>) -> Item {
    Item { menu, sub: None, label, id, shortcut }
}

const fn sub(menu: &'static str, sub: &'static str, label: &'static str, id: &'static str, shortcut: Option<&'static str>) -> Item {
    Item { menu, sub: Some(sub), label, id, shortcut }
}

const fn sep(menu: &'static str) -> Item {
    Item { menu, sub: None, label: "-", id: "", shortcut: None }
}

pub const TOP: [&str; 6] = ["File", "Edit", "Mode", "Window", "Viewport", "Help"];

/// The menu catalog (the target menu tree with our ids).
pub const CATALOG: &[Item] = &[
    it("File", "New Project", "ui.newProject", Some("Ctrl+N")),
    it("File", "Open", "file.open", Some("Ctrl+O")),
    sub("File", "Recent Projects", "Clear", "ui.recent.clear", None),
    sep("File"),
    it("File", "Open Sample Project", "project.sample", None),
    sep("File"),
    it("File", "Close", "file.close", Some(texturecraft_engine::file_cmds::close_shortcut(cfg!(target_os = "macos")))),
    sep("File"),
    it("File", "Save", "file.save", Some("Ctrl+S")),
    it("File", "Save As", "file.saveAs", None),
    sub("File", "More Save Options", "Save As Template", "ui.saveAsTemplate", None),
    sub("File", "More Save Options", "Save and Reduce File Size", "ui.saveReduced", None),
    sub("File", "More Save Options", "Save As Copy", "file.saveCopy", None),
    it("File", "Remove Unused Resources", "file.removeUnused", None),
    sep("File"),
    it("File", "Import Resources", "resource.import", None),
    it("File", "Export Textures", "ui.export", Some("Ctrl+Shift+E")),
    it("File", "Export Mesh", "file.exportMesh", None),
    sep("File"),
    it("File", "Quit", "ui.quit", Some(crate::keymap::quit_shortcut(cfg!(target_os = "macos")))),
    it("Edit", "Undo", "edit.undo", Some("Ctrl+Z")),
    it("Edit", "Redo", "edit.redo", Some("Ctrl+Y")),
    it("Edit", "Project Configuration", "ui.projectConfig", None),
    it("Edit", "Reimport Mesh", "file.reimportMesh", None),
    it("Edit", "Settings", "ui.settings", None),
    it("Mode", "Bake Mesh Maps", "ui.mode.bake", Some("F8")),
    it("Mode", "Painting", "ui.mode.paint", Some("F9")),
    it("Mode", "Rendering", "ui.mode.render", Some("F10")),
    sub("Window", "Views", "Assets", "ui.view.assets", None),
    sub("Window", "Views", "Baking Log", "ui.view.bakingLog", None),
    sub("Window", "Views", "Common Settings", "ui.view.bakeSettings", None),
    sub("Window", "Views", "Display Settings", "ui.view.display", None),
    sub("Window", "Views", "Export", "ui.view.export", None),
    sub("Window", "Views", "History", "ui.view.history", None),
    sub("Window", "Views", "Layers", "ui.view.layers", None),
    sub("Window", "Views", "Log", "ui.view.log", None),
    sub("Window", "Views", "Mesh Map Bakers", "ui.view.meshMapBakers", None),
    sub("Window", "Views", "Mesh Map Settings", "ui.view.bakeMaps", None),
    sub("Window", "Views", "Properties", "ui.view.properties", None),
    sub("Window", "Views", "Renderer Settings", "ui.view.renderer", None),
    sub("Window", "Views", "Shader Settings", "ui.view.shader", None),
    sub("Window", "Views", "Texture Set List", "ui.view.textureSetList", None),
    sub("Window", "Views", "Texture Set Settings", "ui.view.textureSetSettings", None),
    sub("Window", "Toolbars", "Docks", "ui.toolbar.docks", None),
    sub("Window", "Toolbars", "Tools", "ui.toolbar.tools", None),
    sep("Window"),
    sub("Window", "Save UI Layout", "Painting Mode", "ui.layout.save.painting", None),
    sub("Window", "Save UI Layout", "Rendering Mode", "ui.layout.save.rendering", None),
    sub("Window", "Save UI Layout", "Baking Mode", "ui.layout.save.baking", None),
    it("Window", "Load UI Layout", "ui.layout.load", None),
    sep("Window"),
    it("Window", "Hide UI", "ui.hideUi", Some("Tab")),
    it("Window", "Reset UI", "ui.resetUi", None),
    it("Viewport", "Display Material", "viewport.displayMaterial", Some("M")),
    it("Viewport", "Display Next Channel", "viewport.nextChannel", Some("C")),
    it("Viewport", "Display Previous Channel", "viewport.previousChannel", Some("Shift+C")),
    it("Viewport", "Display Next Mesh Map", "viewport.nextMeshMap", Some("B")),
    it("Viewport", "Display Previous Mesh Map", "viewport.previousMeshMap", Some("Shift+B")),
    sep("Viewport"),
    it("Viewport", "Show Entire Mesh/Path", "viewport.frame", Some("F")),
    sep("Viewport"),
    it("Viewport", "Enable Quick Mask", "viewport.quickMask", None),
    it("Viewport", "Edit Quick Mask", "viewport.quickMask.edit", None),
    it("Viewport", "Invert Quick Mask", "viewport.quickMask.invert", Some("I")),
    it("Help", "Release Notes", "ui.help.releaseNotes", None),
    it("Help", "Documentation", "ui.help.docs", None),
    it("Help", "Shortcuts List", "ui.help.shortcuts", None),
    sep("Help"),
    it("Help", "Discord", "ui.help.discord", None),
    it("Help", "Report a Bug", "ui.help.bug", None),
    it("Help", "Show Log", "ui.help.showLog", None),
    it("Help", "Export Log", "ui.help.exportLog", None),
    sep("Help"),
    #[cfg(not(target_arch = "wasm32"))]
    it("Help", "Check for Updates", "ui.help.checkForUpdates", None),
    it("Help", "About TextureCraft", "ui.about", None),
];

/// Ids the shell handles itself.
fn is_ui(id: &str) -> bool {
    id.starts_with("ui.")
}

/// Shell items that act on the open project: greyed while none is open
fn ui_needs_project(id: &str) -> bool {
    matches!(id, "ui.export" | "ui.projectConfig" | "ui.uvChecker" | "ui.mode.bake" | "ui.mode.paint" | "ui.mode.render" | "ui.saveAsTemplate")
}

/// Menu items the reference has and TextureCraft has no function for yet: shown greyed with the
/// hint "Not available yet", never run, and not listed as implemented
pub const UNAVAILABLE: [&str; 4] = ["ui.saveReduced", "ui.view.pythonConsole", "ui.view.onlineAssets", "ui.toolbar.plugins"];

/// The text of a menu item: the Properties view names the tool, as "Properties - Paint", while a
/// project is open
fn item_label(app: &TextureCraftApp, item: &Item) -> String {
    if item.id == "ui.view.properties" && app.session.project_open {
        return format!("{} - {}", tr(item.label), tr(app.session.tool.tool.label()));
    }

    tr(item.label).to_string()
}

fn submenu_enabled(app: &TextureCraftApp, name: &str) -> bool {
    name != "More Save Options" || app.session.project_open
}

/// The tooltip the reference shows on a menu item
fn tooltip_of(id: &str) -> Option<&'static str> {
    match id {
        "ui.saveAsTemplate" => Some("Save as template"),
        _ => None,
    }
}

/// Whether an item can run now
pub fn enabled(app: &TextureCraftApp, id: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if app.save_job.is_some() && crate::manual_save::is_save(id) {
        return false;
    }

    // The open project waits for the one being read
    #[cfg(not(target_arch = "wasm32"))]
    if app.loading() {
        return false;
    }

    if UNAVAILABLE.contains(&id) {
        return false;
    }

    if id == "ui.manipulator.toggle" {
        return app.session.project_open && app.ui.mode == Mode::Painting;
    }
    if id.starts_with("ui.manipulator.") {
        use crate::frame_gizmo::warp_toolbar::{GizmoMode, TransformTarget};
        return TransformTarget::of(app).is_some_and(|target| id != "ui.manipulator.surface" || target.supports(GizmoMode::PlaceOnSurface));
    }
    if id == "layer.instantiateAll" && app.session.set_count() < 2 {
        return false;
    }
    if id == "ui.soloTextureSet" {
        return app.session.project_open && app.session.doc.project.texture_sets.len() > 1;
    }

    if matches!(id, "ui.toggleSymmetry" | "ui.toggleLazy" | "ui.brush.smaller" | "ui.brush.larger") {
        return app.session.project_open && app.ui.mode == Mode::Painting;
    }

    if id == "ui.recent.clear" {
        return !app.ui.recent.is_empty();
    }

    // Opening the import dialog is independent of importing into a project
    #[cfg(not(target_arch = "wasm32"))]
    if id == "resource.import" {
        return true;
    }

    if let Some(panel) = crate::docking::view_panel(id) {
        let mode = if app.session.project_open { app.ui.mode } else { Mode::Painting };
        return panel.available_in(mode);
    }

    if app.ui.mode != Mode::Painting && (id.starts_with("tool.") || id.starts_with("viewport.quickMask")) {
        return false;
    }

    if id == "ui.layout.manage" {
        return !app.ui.named_layouts.is_empty();
    }

    if id == "ui.layout.swap" && app.session.stroke_active() {
        return false;
    }

    // A shortcut has no explicit layer to toggle
    if id == "mask.toggle" && app.session.selected_layer().is_none() {
        return false;
    }

    if is_ui(id) {
        return app.session.project_open || !ui_needs_project(id);
    }

    // Scripts may pick any tool, but the shelf and its shortcuts offer only those that can act
    let tool = match id {
        "tool.clone.relative" | "tool.clone.absolute" => Some(Tool::Clone),
        _ => id.strip_prefix("tool.").and_then(|tool_id| Tool::ALL.into_iter().find(|tool| tool.id() == tool_id)),
    };
    if tool.is_some_and(|tool| !app.session.tool_usable(tool)) {
        return false;
    }

    texturecraft_engine::find(id).is_some_and(|command| texturecraft_engine::check_enabled(command, &app.session).is_ok())
}

/// Whether an id is implemented at all (parity report).
pub fn implemented(id: &str) -> bool {
    !UNAVAILABLE.contains(&id) && is_ui(id) || texturecraft_engine::find(id).is_some()
}

/// Invoke a menu item (menus, shortcuts, palette, control channel `ui.menu.invoke`)
pub fn invoke(app: &mut TextureCraftApp, ctx: &egui::Context, id: &str) {
    if !enabled(app, id) {
        return;
    }

    if (id == "file.close" || (cfg!(target_arch = "wasm32") && id == "file.open"))
        && crate::windows::ask_to_save(app, crate::state::Unsaved::Command(id.into()))
    {
        return;
    }

    if let Some(panel) = crate::docking::view_panel(id) {
        if crate::rail_popup::is_rail_panel(panel) {
            crate::rail_popup::toggle(app, panel);
        } else {
            app.ui.dock.toggle(panel);
        }
        return;
    }

    match id {
        "ui.recent.clear" => app.ui.recent.clear(),
        "ui.newProject" => crate::new_project_advanced::open(app),
        "layer.instantiateAll" => {
            if let Some(layer) = app.session.selected_layer() {
                crate::instance_targets::open(app, layer);
            }
        }
        "ui.export" => app.ui.windows.export = true,

        // The mesh export options come first; their Export leads to the file choice
        "file.exportMesh" => app.ui.windows.mesh_export_options = Some(app.session.project_id),
        "ui.quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        #[cfg(not(target_arch = "wasm32"))]
        "ui.projectConfig" => crate::project_config::open(app),
        "ui.saveAsTemplate" => crate::windows::save_as_template(app),

        // The browser cannot change the mesh file, so open Display instead
        #[cfg(target_arch = "wasm32")]
        "ui.projectConfig" => crate::rail_popup::open(app, crate::docking::Panel::Display),
        "ui.settings" => app.ui.windows.settings = true,
        "ui.soloTextureSet" => {
            app.run("textureSet.visibility", serde_json::json!({"mode":"solo"}));
        }
        "ui.manipulator.toggle" => {
            let show = !app.session.doc.project.display.projection_gizmos;
            app.run("display.set", serde_json::json!({"projectionGizmos": show}));
        }
        "ui.selectAllLayers" => crate::dock::request_select_all(app, ctx),
        // The viewport reads the resolved key for the duration of the hold
        "ui.pickLayer" | "ui.hold.stencil" | "ui.hold.clone" | "ui.hold.ignoreStencil" | "ui.hold.resume" => {}
        key if key.starts_with("ui.manipulator.") => {
            if let Some(target) = crate::frame_gizmo::warp_toolbar::TransformTarget::of(app) {
                target.settings(app).shortcut(key);
            }
        }
        "ui.toggleSymmetry" => crate::symmetry::toggle_brush(app),
        "ui.toggleLazy" => {
            let lazy = crate::toolbar::toggled_lazy_distance(app.session.tool.brush.lazy);
            app.run("tool.brush", serde_json::json!({ "lazy": lazy }));
        }
        "ui.brush.smaller" | "ui.brush.larger" => {
            const STEP: f32 = 1.15;
            let scale = if id == "ui.brush.larger" { STEP } else { 1.0 / STEP };
            let size = (app.session.tool.brush.size * scale).clamp(MIN_BRUSH_SIZE, MAX_BRUSH_SIZE);
            app.run("tool.brush", serde_json::json!({"size": size * 100.0 / MAX_BRUSH_SIZE}));
        }
        "ui.mode.bake" => app.ui.mode = Mode::Baking,
        "ui.mode.paint" => app.ui.mode = Mode::Painting,
        "ui.mode.render" => app.ui.mode = Mode::Rendering,
        "ui.hideUi" => app.ui.hide_ui = !app.ui.hide_ui,
        "ui.wireframe" => app.ui.mesh_wireframe = !app.ui.mesh_wireframe,
        "ui.navButtons" => app.ui.nav_buttons = !app.ui.nav_buttons,
        "ui.resetPanelLayout" => app.ui.reset_panel_layout(),
        "ui.resetUi" => app.ui.windows.confirm_reset_ui = true,
        "ui.layout.save" => {
            let mode = app.ui.mode;
            crate::windows::save_layout(app, mode);
        }
        "ui.layout.save.painting" => crate::windows::save_layout(app, Mode::Painting),
        "ui.layout.save.rendering" => crate::windows::save_layout(app, Mode::Rendering),
        "ui.layout.save.baking" => crate::windows::save_layout(app, Mode::Baking),
        "ui.layout.load" => crate::windows::load_layout(app),
        "ui.toolbar.docks" => app.ui.toolbar_docks = !app.ui.toolbar_docks,
        "ui.toolbar.tools" => app.ui.toolbar_tools = !app.ui.toolbar_tools,
        "ui.layout.saveAs" => app.ui.layout_dialog = Some(crate::named_layouts::LayoutDialog::Save(String::new())),
        "ui.layout.manage" => app.ui.layout_dialog = Some(crate::named_layouts::LayoutDialog::Manage { renaming: None, deleting: None }),
        "ui.uvChecker" => {
            app.run("viewport.view", json!({"mode": "uvChecker"}));
        }
        "ui.layout.split" => app.ui.layout = ViewLayout::Split,
        "ui.layout.3d" => app.ui.layout = ViewLayout::Only3D,
        "ui.layout.2d" => app.ui.layout = ViewLayout::Only2D,
        "ui.layout.swap" => app.ui.swap_views = !app.ui.swap_views,
        "ui.help.shortcuts" => {
            app.ui.windows.shortcuts = false;
            app.ui.windows.settings = true;
            app.ui.windows.settings_page = crate::settings_window::SettingsPage::Shortcuts;
            if let Some(draft) = &mut app.ui.windows.settings_draft {
                draft.page = crate::settings_window::SettingsPage::Shortcuts;
            }
        }
        "ui.about" => app.ui.windows.about = true,
        #[cfg(not(target_arch = "wasm32"))]
        "ui.help.checkForUpdates" => crate::updates_ui::request_check(app, ctx),
        "ui.help.discord" => ctx.open_url(egui::OpenUrl::new_tab("https://discord.gg/artcraft")),
        "ui.help.website" => ctx.open_url(egui::OpenUrl::new_tab("https://getartcraft.com/apps/texturecraft")),
        "ui.help.docs" => ctx.open_url(egui::OpenUrl::new_tab("https://github.com/storytold/texturecraft#readme")),
        "ui.help.releaseNotes" => ctx.open_url(egui::OpenUrl::new_tab("https://github.com/storytold/texturecraft/releases")),
        "ui.help.showLog" => crate::windows::show_log(app, ctx),
        "ui.help.exportLog" => crate::windows::export_log(app),
        "ui.help.bug" => ctx.open_url(egui::OpenUrl::new_tab("https://github.com/storytold/texturecraft/issues")),
        _ => {
            if crate::windows::file_action(app, ctx, id) {
                return;
            }

            app.run(id, Value::Null);
        }
    }
}

/// The menus, then the mode label at the right of `ui` (the strip `titlebar::show` lays out).
pub fn menu_bar(app: &mut TextureCraftApp, ui: &mut egui::Ui) {
    let tk = Tokens::get(ui.ctx());
    egui::MenuBar::new().ui(ui, |ui| {
        let ctx = ui.ctx().clone();
        let menus = TOP.as_slice();
        #[cfg(any(target_os = "macos", test))]
        let menus = if app.native_menu.is_some() { &[] } else { menus };
        for &top in menus {
            ui.menu_button(tr(top), |ui| {
                ui.set_min_width(220.0);
                let mut current_sub: Option<&str> = None;
                let items: Vec<Item> = CATALOG.iter().filter(|i| i.menu == top).copied().collect();
                for item in &items {
                    if let Some(s) = item.sub {
                        if current_sub == Some(s) {
                            continue;
                        }

                        current_sub = Some(s);
                        ui.add_enabled_ui(submenu_enabled(app, s), |ui| {
                            ui.menu_button((menu_mark(ui, None), tr(s)), |ui| {
                                if s == "Recent Projects" {
                                    for path in app.ui.recent.clone() {
                                        if ui.button((menu_mark(ui, None), path.as_str())).clicked() {
                                            #[cfg(not(target_arch = "wasm32"))]
                                            crate::windows::open_path(app, &path);
                                            ui.close();
                                        }
                                    }
                                    ui.separator();
                                }
                                for x in items.iter().filter(|x| x.sub == Some(s)) {
                                    menu_item(app, &ctx, ui, x);
                                }
                            })
                        });
                        continue;
                    }

                    if item.label == "-" {
                        ui.separator();
                        continue;
                    }

                    menu_item(app, &ctx, ui, item);
                }
            });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mode = match app.ui.mode {
                Mode::Painting => tr("Painting"),
                Mode::Baking => tr("Baking"),
                Mode::Rendering => tr("Rendering"),
            };
            ui.label(egui::RichText::new(mode).size(11.0).color(tk.text_dim));
        });
    });
}

/// The check mark an item shows: view items, toolbars and Hide UI (None: not checkable)
pub fn checked(app: &TextureCraftApp, id: &str) -> Option<bool> {
    match id {
        "viewport.quickMask" => Some(!app.session.project_open || app.session.quick_mask.enabled),
        "ui.navButtons" => Some(app.ui.nav_buttons),
        "ui.hideUi" => Some(app.ui.hide_ui),
        "ui.toolbar.docks" => Some(app.ui.toolbar_docks),
        "ui.toolbar.tools" => Some(app.ui.toolbar_tools),
        "camera.perspective" => Some(!app.session.camera.ortho),
        "camera.orthographic" => Some(app.session.camera.ortho),
        id => crate::docking::view_panel(id).map(|p| app.ui.dock.is_open(p)),
    }
}

/// Reserve the same checkmark column for actions, submenu headings and recent paths.
fn menu_mark(ui: &egui::Ui, checked: Option<bool>) -> egui::Atom<'static> {
    egui::Atom::paint(egui::Vec2::splat(ui.spacing().icon_width), move |ui, args| {
        if checked == Some(true) {
            ui.painter().text(
                args.rect.center(),
                egui::Align2::CENTER_CENTER,
                egui_phosphor::regular::CHECK,
                egui::TextStyle::Button.resolve(ui.style()),
                args.fallback_text_color,
            );
        }
    })
}

fn menu_item(app: &mut TextureCraftApp, ctx: &egui::Context, ui: &mut egui::Ui, item: &Item) {
    let on = enabled(app, item.id);
    let checked = checked(app, item.id);
    let mut b = egui::Button::new((menu_mark(ui, checked), item_label(app, item)));
    if let Some(sc) = app.bindings.menu_shortcut(item.id) {
        b = b.shortcut_text(sc);
    }
    if let Some(c) = checked {
        // Keep the accessible checked state; the checkmark supplies the visual state
        b = b.selected(c);
        b.set_class(egui::Button::CLASS_SELECTED, false);
    }
    let mut response = ui.add_enabled(on, b);
    if let Some(tip) = tooltip_of(item.id) {
        response = response.on_hover_text(tr(tip));
    }
    if UNAVAILABLE.contains(&item.id) {
        response = response.on_disabled_hover_text(tr(crate::unavailable::NOT_AVAILABLE));
    }
    if response.clicked() {
        invoke(app, ctx, item.id);
        ui.close();
    }
}

/// Keys from a floating panel run the app's configured shortcuts when the main window allows them.
#[cfg(not(target_arch = "wasm32"))]
pub fn forwarded_shortcuts(app: &mut TextureCraftApp, ctx: &egui::Context, mut events: Vec<egui::Event>, held: Modifiers) {
    // Keys blocked now must not run later, once the modal or key capture has closed
    if events.is_empty() || app.ui.windows.editing_shortcuts() || crate::keymap::capturing(ctx) || crate::docking::input_blocked(app, ctx) {
        return;
    }

    if app.paint_release.defer_shortcuts(&mut events, held, app.session.project_id) {
        return;
    }

    dispatch_forwarded_shortcuts(app, ctx, events, held);
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn dispatch_forwarded_shortcuts(app: &mut TextureCraftApp, ctx: &egui::Context, events: Vec<egui::Event>, held: Modifiers) {
    if app.ui.windows.editing_shortcuts() || crate::keymap::capturing(ctx) || crate::docking::input_blocked(app, ctx) {
        return;
    }

    app.bindings.sync(&app.ui.keymap, craft_keymap::egui::platform(ctx));
    for event in events {
        let event = forwarded_press(&app.bindings, event, held);
        if !matches!(event, egui::Event::Key { pressed: true, repeat: false, .. }) {
            continue;
        }

        let Some(id) = app.bindings.command_of(&event) else { continue };
        run_shortcut(app, ctx, &id);
    }
}

/// The press a floating panel's event stands for. Cut and Paste with Shift alone are Shift+Delete
/// and Shift+Insert when something is bound to them, and clipboard shortcuts otherwise.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn forwarded_press(bindings: &crate::keymap::Bindings, event: egui::Event, held: Modifiers) -> egui::Event {
    let shift_key = match event {
        egui::Event::Cut => Some(Key::Delete),
        egui::Event::Paste(_) => Some(Key::Insert),
        _ => None,
    };
    if let Some(key) = shift_key.filter(|_| shift_only(held) && !bindings.shift_clipboard_is_free(&event)) {
        return egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: held };
    }

    clipboard_key(&event, held).unwrap_or(event)
}

/// Layer shortcuts act on the selected effect instead of its layer (copy, cut, duplicate,
/// remove), and paste a copied effect onto the selection.
fn effect_command<'a>(app: &TextureCraftApp, id: &'a str) -> &'a str {
    let effect = matches!(app.session.target, texturecraft_engine::StackTarget::Effect(_));
    match id {
        "layer.copy" if effect => "effect.copy",
        "layer.cut" if effect => "effect.cut",
        "layer.duplicate" if effect => "effect.duplicate",
        "layer.remove" if effect => "effect.remove",
        "layer.paste" if enabled(app, "effect.paste") => "effect.paste",
        _ => id,
    }
}

/// Whether the recovery dialog receives Escape ahead of the shortcut dispatcher
fn recovery_takes_escape(app: &TextureCraftApp, ctx: &egui::Context) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return crate::autosave_recovery::visible(app) && !crate::autosave_recovery::escape_taken(app, ctx);
    #[cfg(target_arch = "wasm32")]
    return {
        let _ = (app, ctx);
        false
    };
}

/// Runs the commands bound to the keys pressed this frame, with no widget but the viewport focused, outside key capture
pub fn shortcuts(app: &mut TextureCraftApp, ctx: &egui::Context) {
    #[cfg(not(target_arch = "wasm32"))]
    if app.loading() {
        return;
    }

    let modal = crate::held_dialogs::HeldDialogs::input_layer(ctx, &app.ui.windows);
    let settings_layer = crate::held_dialogs::HeldDialogs::layer(crate::settings_window::SETTINGS_WINDOW_ID);
    if modal.is_none_or(|layer| layer == settings_layer) && (app.ui.windows.editing_shortcuts() || crate::keymap::capturing(ctx)) {
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    if crate::updates_ui::blocks_input(app) {
        return;
    }

    if crate::framework::widget_has_keyboard(ctx) {
        app.bindings.focus_clicked_view(ctx);
        return;
    }

    // Route unhandled window actions back through the shortcuts and Path tool
    for (key, taken) in [(Key::Escape, crate::framework::take_window_cancel(ctx)), (Key::Enter, crate::framework::take_window_submit(ctx))] {
        if taken {
            let escape = craft_ui::runtime::keys::escape_mods(ctx).filter(|_| key == Key::Escape);
            ctx.input_mut(|i| {
                // A submit's Enter had no Ctrl or Cmd; one that came down later in the pass is not its own
                let (shift, alt) = escape.map_or((i.modifiers.shift, i.modifiers.alt), |held| (held.shift, held.alt));
                let modifiers = Modifiers { shift, alt, ..Modifiers::NONE };
                i.events.insert(0, egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers });
            });
        }
    }

    // The dispatcher reads clipboard events as shortcuts; a pasted image also means Ctrl+V
    // Unbound Shift+Delete and Shift+Insert use the standard cut and paste shortcuts
    ctx.input_mut(|input| {
        let held = input.modifiers;
        let aliases: Vec<_> = input
            .events
            .iter()
            .filter(|event| matches!(event, egui::Event::PasteImage(_)) || (shift_only(held) && app.bindings.shift_clipboard_is_free(event)))
            .filter_map(|event| clipboard_key(event, held))
            .collect();
        input.events.extend(aliases);
    });

    // Let the innermost popup consume Escape before cancelling the active tool
    // The Output templates drop popup handles Escape outside egui's popup registry
    let popup_open = egui::Popup::is_any_open(ctx) || app.ui.export.pending_drop.is_some();
    let point_pick_armed = crate::generator_point_pick::armed(ctx).is_some();
    let mut cancel_point_pick = false;
    let picker_open = crate::color_picker::open_window(ctx).is_some();

    let nothing_focused = !crate::framework::widget_has_keyboard(ctx);

    // A modal (egui's own, or one of our dialogs) holds the keys; egui's modals close on Escape themselves
    let any_modal = modal.is_some();

    // A dialog answers its own keys only while it is on top: one opened over it (Unsaved Changes) answers first
    let on_top = |id: &str| modal.is_none_or(|layer| layer == crate::held_dialogs::HeldDialogs::layer(id));
    let over_set_list = crate::texture_set_list::pointer_over(ctx);
    let mut set_list_keys = (false, false);
    let log_copies = crate::log_panel::takes_copy(app, ctx);
    let recovery_takes_escape = recovery_takes_escape(app, ctx);
    let commands_to_invoke = ctx.input_mut(|input| {
        // egui's label selection copies on these events at the end of the frame
        let copies: Vec<_> = input.events.iter().filter(|event| matches!(event, egui::Event::Copy | egui::Event::Cut)).cloned().collect();
        if log_copies {
            input.events.retain(|event| !matches!(event, egui::Event::Copy));
        }

        // Escape and Enter answer the Reset UI question first, even when a shortcut binds them
        let confirming_reset = app.ui.windows.confirm_reset_ui && on_top(crate::windows::RESET_UI_DIALOG_ID);
        if confirming_reset && !popup_open {
            crate::windows::reset_ui_keys(app, input, nothing_focused);
        }

        #[cfg(not(target_arch = "wasm32"))]
        if recovery_takes_escape {
            crate::autosave_recovery::keys_in(app, input);
        }

        // F2 renames the selected template on Output templates, before its 3D view binding
        if app.ui.windows.export
            && on_top(crate::export_window::DIALOG_ID)
            && app.ui.export.tab == 1
            && app.ui.export.ask.is_none()
            && input.consume_key(Modifiers::NONE, Key::F2)
        {
            app.ui.export.rename_key = true;
        }

        // Keep the texture set list's shortcuts inactive behind a dialog
        if over_set_list && !any_modal {
            let menu = input.consume_key(Modifiers::SHIFT, Key::F10) || input.consume_key(Modifiers::NONE, Key::Menu);
            set_list_keys = (input.consume_key(Modifiers::NONE, Key::F2), menu);
        }

        // Nothing behind a modal runs from a shortcut
        let commands = if any_modal { Vec::new() } else { app.bindings.dispatch(input) };
        for copy in copies {
            if !input.events.contains(&copy) {
                input.events.push(copy);
            }
        }

        let export = &app.ui.export;
        let escape_is_free = !popup_open && !picker_open;
        let export_is_top = app.ui.windows.export && on_top(crate::export_window::DIALOG_ID);

        // Local export inputs handle Escape during drawing
        let export_input_active = app.ui.windows.export && (export.field_had_keyboard || export.pending_drop.is_some() || export.renaming.is_some());
        if confirming_reset {
            // Its keys were handled before the shortcuts ran
        } else if app.ui.windows.instance_targets.is_some() && on_top(crate::instance_targets::DIALOG_ID) && escape_is_free {
            if input.consume_key(Modifiers::NONE, Key::Escape) {
                app.ui.windows.instance_targets = None;
            }
        } else if escape_is_free && export.ask.is_some() && on_top(crate::export_templates::ASK_DIALOG_ID) && input.consume_key(Modifiers::NONE, Key::Escape) {
            // The Output templates question: Escape answers it with the safe choice
            app.ui.export.ask = None;
        } else if app.ui.windows.project_config.is_some() && on_top(crate::windows::PROJECT_CONFIG_DIALOG_ID) {
            // Its keys are Escape (close) and Enter (OK); a stroke in progress isn't touched
            #[cfg(not(target_arch = "wasm32"))]
            crate::project_config::keys_in(app, input, nothing_focused, popup_open);
        } else if app.ui.windows.import_resources.is_some() && on_top(crate::windows::IMPORT_RESOURCES_DIALOG_ID) {
            #[cfg(not(target_arch = "wasm32"))]
            crate::import_resources::keys_in(app, input, nothing_focused, popup_open);
        } else if recovery_takes_escape {
            // Recovery handled Escape before shortcuts
        } else if popup_open || export_input_active {
            // The open list, dialog or export input handles the key
        } else if any_modal && !export_is_top {
            // The interface behind the dialog waits for its answer
        } else if !export_is_top && escape_is_free && app.layer_pick_list.is_some() && input.consume_key(Modifiers::NONE, Key::Escape) {
            // The list opens over an armed eyedropper or point pick, so it closes first
            app.layer_pick_list = None;
        } else if app.picking_color.is_some() && input.consume_key(Modifiers::NONE, Key::Escape) {
            // The screen color pick owns Escape even with Export open
            app.picking_color = None;
        } else if export_is_top {
            if escape_is_free {
                crate::export_window::keys_in(app, input);
            }
        } else if point_pick_armed && input.consume_key(Modifiers::NONE, Key::Escape) {
            cancel_point_pick = true;
        } else if !escape_is_free {
            // The picker window handles the key
        } else if app.properties_popup.is_some() && input.consume_key(Modifiers::NONE, Key::Escape) {
            app.properties_popup = None;
        } else if crate::rail_popup::is_visible(app) && input.consume_key(Modifiers::NONE, Key::Escape) {
            app.ui.rail_panel = None;
        } else if app.picking_id_color.is_some() && input.consume_key(Modifiers::NONE, Key::Escape) {
            crate::id_color_pick::IdColorPick::end(app);
        } else if app.picking_symmetry_plane && input.consume_key(Modifiers::NONE, Key::Escape) {
            app.picking_symmetry_plane = false;
        } else if app.ui.mode == Mode::Painting && input.consume_key(Modifiers::NONE, Key::Escape) {
            app.session.cancel_stroke();
            app.session.cancel_path();
        }

        commands
    });

    if cancel_point_pick {
        crate::generator_point_pick::set(ctx, None);
    }
    crate::texture_set_list::take_keys(ctx, set_list_keys.0, set_list_keys.1);

    for (id, view) in commands_to_invoke {
        run_local_shortcut(app, ctx, &id, view);
    }
}

/// A click frames the pressed canvas. A local key uses the hovered canvas
fn run_local_shortcut(app: &mut TextureCraftApp, ctx: &egui::Context, id: &str, clicked: Option<egui::Id>) {
    if id != "viewport.frame" {
        return run_shortcut(app, ctx, id);
    }

    // An earlier shortcut may have changed the mode or layout since these views were drawn
    let uv_visible = app.ui.layout != ViewLayout::Only3D && (app.ui.mode == Mode::Painting || crate::viewport::bake_painting(app));
    let targets = |id| match clicked {
        Some(view) => view == id,
        None => ctx.read_response(id).is_some_and(|view| view.enabled() && view.contains_pointer()),
    };
    let target_uv = targets(crate::viewport::view_2d_id());
    let target_model = targets(crate::viewport::view_3d_id());
    if uv_visible && (target_uv || (target_model && app.ui.layout == ViewLayout::Only2D)) {
        if enabled(app, id) {
            app.uv_view_reset = true;
        }
    } else {
        // Preserve earlier UV requests over 3D. A shortcut outside the canvases still frames both
        let camera_only = target_uv || target_model;
        let pending = app.uv_view_reset;
        invoke(app, ctx, id);
        if camera_only {
            app.uv_view_reset = pending;
        }
    }
}

/// A viewport click that ended a text edit should run without dispatching any keys typed into the field
pub(crate) fn after_edit(app: &mut TextureCraftApp, ctx: &egui::Context) {
    for (id, view) in app.bindings.take_editing_clicks() {
        run_local_shortcut(app, ctx, id, Some(view));
        ctx.request_repaint();
    }
}

/// Runs the command a shortcut is bound to. A layer copy or cut also puts the layer's name on the system clipboard:
/// Ctrl+V reaches the app only while that clipboard holds text or an image.
fn run_shortcut(app: &mut TextureCraftApp, ctx: &egui::Context, id: &str) {
    if matches!(id, "layer.copy" | "layer.cut")
        && let Some(layer) = app.session.selected_layer().and_then(|layer| app.session.doc.project.layers.get(&layer))
    {
        ctx.copy_text(layer.name.clone());
    }

    invoke(app, ctx, effect_command(app, id));
}

/// The desktop and web shells turn Ctrl+C, Ctrl+X and Ctrl+V (and Ctrl+Insert, Shift+Delete,
/// Shift+Insert) into clipboard events instead of key presses. Outside a text field they are the
/// shortcuts bound to Ctrl+C, Ctrl+X and Ctrl+V (copy, cut and paste a layer by default).
fn clipboard_key(event: &egui::Event, held: Modifiers) -> Option<egui::Event> {
    let key = match event {
        egui::Event::Copy => Key::C,
        egui::Event::Cut => Key::X,
        egui::Event::Paste(_) | egui::Event::PasteImage(_) => Key::V,
        _ => return None,
    };
    let modifiers = if shift_only(held) { Modifiers::COMMAND } else { held | Modifiers::COMMAND };
    Some(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers })
}

/// Shift alone is held: a clipboard event that came from Shift+Delete or Shift+Insert.
fn shift_only(held: Modifiers) -> bool {
    held.shift && !(held.command || held.ctrl || held.mac_cmd || held.alt)
}
