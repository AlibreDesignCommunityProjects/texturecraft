//! Keyboard shortcuts: every menu item and every command a key can run, the user's
//! overrides (one line per alternative or an empty value for unbound), conflict detection and
//! the shortcut editor window (Help ▸ Shortcuts list) and the Edit ▸ Settings ▸ Shortcuts page.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crate::shortcut_dispatch::Dispatcher;
use craft_keymap::{Active, Chord, CommandDef, CommandRef, ConflictKind, KeyInput, Layout, Lookup, Mods, Overrides, Platform, Scope, Scopes, Trigger};
use egui::{Event, Id, Key, KeyboardShortcut, Modifiers, RichText, vec2};
use egui_phosphor::regular as ic;

use crate::TextureCraftApp;
use crate::i18n::{n_, tr, trf};
use crate::menus::CATALOG;
use crate::theme::Tokens;
use crate::unavailable::NOT_AVAILABLE;
use crate::widgets::{icon_button, section};

mod action;
mod button;
mod capture;
mod editor;
mod hold;
mod mouse;
mod route;
mod routing;
pub(crate) use hold::Hold;
pub(crate) use mouse::Mouse;
mod shortcut_list_entry;

use shortcut_list_entry::ShortcutListEntry;

pub type Keymap = BTreeMap<String, String>;

/// Something a shortcut can trigger.
#[derive(PartialEq, Eq)]
pub struct Binding {
    pub id: &'static str,
    /// Menu (or command group) it belongs to.
    pub group: &'static str,
    pub label: &'static str,
    pub default: Option<&'static str>,
}

/// Rows the reference lists whose function TextureCraft does not have yet, as (listed before the
/// row of this id, action, shortcut). Settings > Shortcuts shows them disabled.
///
/// They are not in [`bindings`], so no key runs them, but another item given their key is reported
/// as sharing it.
pub static NOT_AVAILABLE_ACTIONS: [(&str, Binding); 2] = [
    ("file.reimportMesh", Binding { id: "ui.pauseEngine", group: "Commands", label: "Pause Engine Computation", default: Some("Shift+Esc") }),
    ("viewport.frame", Binding { id: "ui.toggleAnimation", group: "Viewport", label: "Toggle animation", default: Some("Space") }),
];

/// Shortcut reference rows shown before Reimport mesh. Their example keys stay available to bind.
pub const REFERENCE_ACTIONS: [Binding; 7] = [
    Binding { id: "ui.particles.paint", group: "Tools", label: "Paint with particles", default: Some("Ctrl+1") },
    Binding { id: "ui.particles.erase", group: "Tools", label: "Erase with particles", default: Some("Ctrl+2") },
    Binding { id: "ui.particles.project", group: "Tools", label: "Project with particles", default: Some("Ctrl+3") },
    Binding { id: "ui.warpEdit", group: "Viewport", label: "Toggle warp editing", default: Some("Shift+V") },
    Binding {
        id: "ui.layer.copyContent",
        group: "Layers",
        label: "Copy paint and effects only",
        default: Some(if cfg!(target_os = "macos") { "Ctrl+Alt+C" } else { "Ctrl+Shift+C" }),
    },
    Binding {
        id: "ui.layer.pasteContent",
        group: "Layers",
        label: "Paste paint and effects only",
        default: Some(if cfg!(target_os = "macos") { "Ctrl+Alt+V" } else { "Ctrl+Shift+V" }),
    },
    Binding { id: "ui.geometry.exclude", group: "Viewport", label: "Hide excluded geometry", default: Some("Alt+H") },
];

fn unavailable_before(id: &str) -> impl Iterator<Item = &'static Binding> + '_ {
    let reference = REFERENCE_ACTIONS.iter().filter(move |row| id == if row.id == "ui.warpEdit" { "ui.manipulator.translate" } else { "file.reimportMesh" });
    reference.chain(NOT_AVAILABLE_ACTIONS.iter().filter(move |(before, _)| *before == id).map(|(_, row)| row))
}

pub(crate) const fn quit_shortcut(mac: bool) -> &'static str {
    if mac { "Ctrl+Q" } else { "Alt+F4" }
}

const LISTED_SHORTCUTS: &[ShortcutListEntry] = &[
    ShortcutListEntry::new("ui.hideUi", "Hide UI", Some("Tab")),
    ShortcutListEntry::new("edit.undo", "Undo", Some("Ctrl+Z")),
    ShortcutListEntry::new("edit.redo", "Redo", Some("Ctrl+Y")),
    ShortcutListEntry::new("file.open", "Open project", Some("Ctrl+O")),
    ShortcutListEntry::new("file.close", "Close project", Some(texturecraft_engine::file_cmds::close_shortcut(cfg!(target_os = "macos")))),
    ShortcutListEntry::new("file.save", "Save project", Some("Ctrl+S")),
    ShortcutListEntry::new("file.saveAs", "Save as project", None),
    ShortcutListEntry::new("ui.newProject", "New project", Some("Ctrl+N")),
    ShortcutListEntry::new("ui.quit", "Quit application", Some(crate::keymap::quit_shortcut(cfg!(target_os = "macos")))),
    ShortcutListEntry::new("ui.export", "Export Textures...", Some("Ctrl+Shift+E")),
    ShortcutListEntry::new("ui.manipulator.toggle", "Toggle transform handles", Some("Q")),
    ShortcutListEntry::new("ui.manipulator.grow", "Enlarge transform handles", Some("Plus")),
    ShortcutListEntry::new("ui.manipulator.shrink", "Shrink transform handles", Some("Minus")),
    ShortcutListEntry::new("ui.manipulator.space", "Switch transform coordinate space", Some("T")),
    ShortcutListEntry::new("ui.manipulator.translate", "Move with transform handles", Some("W")),
    ShortcutListEntry::new("ui.manipulator.rotate", "Rotate with transform handles", Some("E")),
    ShortcutListEntry::new("ui.manipulator.scale", "Scale with transform handles", Some("R")),
    ShortcutListEntry::new("ui.manipulator.surface", "Place transform handles on the surface", Some("Shift+W")),
    ShortcutListEntry::new("file.reimportMesh", "Reimport mesh", None),
    ShortcutListEntry::new("ui.mode.bake", "Switch to baking mode", Some("F8")),
    ShortcutListEntry::new("ui.mode.paint", "Switch to edition mode", Some("F9")),
    ShortcutListEntry::new("ui.mode.render", "Switch to rendering mode (path traced)", Some("F10")),
    ShortcutListEntry::new("ui.soloTextureSet", "Show only the selected texture set", Some("Alt+Q")),
    ShortcutListEntry::new("ui.toggleSymmetry", "Toggle symmetry", Some("L")),
    ShortcutListEntry::new("ui.toggleLazy", "Toggle lazy mouse", Some("D")),
    ShortcutListEntry::new("ui.wireframe", "Show mesh wireframe", None),
    ShortcutListEntry::new("camera.perspective", "Camera projection: Perspective view", Some("F5")),
    ShortcutListEntry::new("camera.orthographic", "Camera projection: Orthographic view", Some("F6")),
    ShortcutListEntry::new("viewport.nextChannel", "Display next channel", Some("C")),
    ShortcutListEntry::new("viewport.previousChannel", "Display previous channel", Some("Shift+C")),
    ShortcutListEntry::new("viewport.displayMaterial", "Display material", Some("M")),
    ShortcutListEntry::new("viewport.nextMeshMap", "Display next mesh map", Some("B")),
    ShortcutListEntry::new("viewport.previousMeshMap", "Display previous mesh map", Some("Shift+B")),
    ShortcutListEntry::new("viewport.frame", "Show entire mesh/path", Some("F")),
    ShortcutListEntry::new("camera.next", "Select next camera", None),
    ShortcutListEntry::new("camera.previous", "Select previous camera", None),
    ShortcutListEntry::new("ui.brush.smaller", "Decrease brush size", Some("OpenBracket")),
    ShortcutListEntry::new("ui.brush.larger", "Increase brush size", Some("CloseBracket")),
    ShortcutListEntry::new("ui.selectAllLayers", "Select all visible layer rows", None),
    ShortcutListEntry::new("tool.path", "Path", None),
    ShortcutListEntry::new("viewport.quickMask.toggleEdit", "Toggle quick mask editing", Some("U")),
    ShortcutListEntry::new("viewport.quickMask.clear", "Clear quick mask", Some("Y")),
    ShortcutListEntry::new("viewport.quickMask", "Enable quick mask", None),
    ShortcutListEntry::new("viewport.quickMask.edit", "Edit quick mask", None),
    ShortcutListEntry::new("viewport.quickMask.invert", "Invert quick mask", Some("I")),
    ShortcutListEntry::new("ui.layout.split", "Viewers layout: 3D/2D", Some("F1")),
    ShortcutListEntry::new("ui.layout.3d", "Viewers layout: 3D only", Some("F2")),
    ShortcutListEntry::new("ui.layout.2d", "Viewers layout: 2D only", Some("F3")),
    ShortcutListEntry::new("ui.layout.swap", "Viewers layout: Swap 3D/2D", Some("F4")),
    ShortcutListEntry::new("ui.layout.saveAs", "Save current layout as...", None),
    ShortcutListEntry::new("ui.layout.manage", "Manage layouts...", None),
    ShortcutListEntry::new("ui.resetPanelLayout", "Reset panel layout", None),
    ShortcutListEntry::new("ui.navButtons", "Navigation buttons", None),
    ShortcutListEntry::new("ui.uvChecker", "UV checker", None),
    ShortcutListEntry::new("ui.bake.highPolyCage", "Show/hide high poly and cage", None),
];

/// The menu a command without a menu entry is listed under, from its id.
fn group_of(id: &str) -> &'static str {
    match id.split('.').next().unwrap_or("") {
        "layer" | "mask" | "effect" | "material" | "textureSet" => "Layers",
        "tool" | "brush" | "alpha" | "text" => "Tools",
        "camera" | "viewport" => "Viewport",
        "file" | "project" | "export" | "resource" => "File",
        "edit" => "Edit",
        "bake" => "Mode",
        _ => "Commands",
    }
}

/// Every bindable item: the menu catalog, then every command that has a default shortcut or that
/// a key can run (see [`texturecraft_engine::CommandSpec::bindable`]).
pub fn bindings() -> &'static [Binding] {
    static ALL: std::sync::OnceLock<Vec<Binding>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut v: Vec<Binding> = Vec::new();
        for entry in LISTED_SHORTCUTS {
            let group = match CATALOG.iter().find(|i| i.id == entry.id) {
                Some(item) => item.menu,
                None => texturecraft_engine::command_specs().iter().find(|c| c.id == entry.id).and_then(|c| c.menu.first().copied()).unwrap_or("Viewport"),
            };
            v.push(Binding { id: entry.id, group, label: entry.label, default: entry.default });
        }
        for i in CATALOG.iter().filter(|i| i.label != "-" && !crate::menus::UNAVAILABLE.contains(&i.id)) {
            if !v.iter().any(|b| b.id == i.id) {
                v.push(Binding { id: i.id, group: i.menu, label: i.label, default: i.shortcut });
            }
        }
        for c in texturecraft_engine::command_specs().iter().filter(|c| c.shortcut.is_some() || c.bindable()) {
            if !v.iter().any(|b| b.id == c.id) {
                v.push(Binding { id: c.id, group: c.menu.first().copied().unwrap_or_else(|| group_of(c.id)), label: c.label, default: c.shortcut });
            }
        }
        v.extend(Hold::ALL.map(Hold::binding));
        v
    })
}

fn default_for(binding: &Binding, platform: Platform) -> Option<&'static str> {
    if matches!(binding.id, "ui.layer.copyContent" | "ui.layer.pasteContent") {
        return Some(match (binding.id, platform.is_mac()) {
            ("ui.layer.copyContent", true) => "Ctrl+Alt+C",
            ("ui.layer.copyContent", false) => "Ctrl+Shift+C",
            (_, true) => "Ctrl+Alt+V",
            (_, false) => "Ctrl+Shift+V",
        });
    }

    if binding.id == "file.close" {
        return Some(texturecraft_engine::file_cmds::close_shortcut(platform.is_mac()));
    }

    if binding.id == "ui.quit" {
        return Some(quit_shortcut(platform.is_mac()));
    }
    binding.default
}

/// The shortcut `b` currently has.
pub fn shortcut<'a>(keymap: &'a Keymap, b: &'a Binding) -> Option<&'a str> {
    shortcut_for(keymap, b, Platform::current())
}

fn shortcut_for<'a>(keymap: &'a Keymap, b: &Binding, platform: Platform) -> Option<&'a str> {
    match keymap.get(b.id) {
        Some(s) => s.lines().next(),
        None => default_for(b, platform),
    }
}

/// The shortcut of item `id` (for menu labels and tooltips).
pub fn shortcut_of<'a>(keymap: &'a Keymap, id: &str) -> Option<&'a str> {
    shortcut_of_for(keymap, id, Platform::current())
}

pub(crate) fn shortcut_of_for<'a>(keymap: &'a Keymap, id: &str, platform: Platform) -> Option<&'a str> {
    bindings().iter().find(|b| b.id == id).and_then(|b| shortcut_for(keymap, b, platform))
}

/// "Label (Shortcut)" for an icon button's tooltip.
pub fn tip(keymap: &Keymap, label: &str, id: &str) -> String {
    match shortcut_of(keymap, id) {
        Some(s) => format!("{label} ({})", shown(s)),
        None => label.to_owned(),
    }
}

/// craft-keymap's text of a shortcut: "Ctrl" here is the command modifier (Cmd on macOS), which the
/// crate writes "Cmd".
fn crate_text(text: &str) -> String {
    text.split('+').map(|part| if part == "Ctrl" { "Cmd" } else { part }).collect::<Vec<_>>().join("+")
}

/// Read "Ctrl+Shift+E" notation.
pub fn parse(text: &str) -> Option<Chord> {
    Chord::parse(&crate_text(text)).ok()
}

/// "Ctrl+Shift+E" notation (the inverse of [`parse`]).
pub fn format_shortcut(sc: &KeyboardShortcut) -> String {
    let m = sc.modifiers;
    let mut s = String::new();
    if m.ctrl && (!m.command || m.mac_cmd) {
        s.push_str("Control+");
    }
    if m.command || m.mac_cmd {
        s.push_str("Ctrl+");
    }
    if m.shift {
        s.push_str("Shift+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    s.push_str(sc.logical_key.name());
    s
}

const BAKE_SHORTCUT: Chord = Chord::new(Mods { shift: true, ..Mods::CMD }, craft_keymap::Key::B);

/// A user binding takes precedence over a newly introduced key or an alternate.
fn unclaimed(overrides: &Overrides, platform: Platform, chord: Chord) -> bool {
    let alternate = Trigger::single(chord);
    let app_scope = Scope::app();
    let mut seen_variant_ids = BTreeSet::new();
    for (key, texts) in overrides.iter() {
        let command;
        let id = if key.contains(' ') {
            let Some(parsed) = CommandRef::parse_key(key) else { continue };
            command = parsed;

            // The shared keymap prefers exact keys, then the first variant in key order
            if command.key_text() != command.id || overrides.get(&command.id).is_some() || !seen_variant_ids.insert(command.id.clone()) {
                continue;
            }

            command.id.as_str()
        } else {
            key
        };

        let claims_alternate = texts
            .iter()
            .filter_map(|text| craft_keymap::Binding::parse(text).ok())
            .any(|binding| binding.scope_or(&app_scope).is_app() && binding.trigger.effective(platform) == alternate);
        if claims_alternate && bindings().iter().any(|binding| binding.id == id) {
            return false;
        }
    }

    true
}

fn alternate_for(id: &str) -> Option<Chord> {
    (id == "ui.mode.bake").then_some(BAKE_SHORTCUT)
}

/// A new default must not displace an explicit assignment later in the action list.
fn yields_to_saved(id: &str) -> bool {
    id.starts_with("ui.manipulator.")
        || id.starts_with("ui.hold.")
        || id.starts_with("viewport.quickMask.")
        || id.starts_with("tool.clone.")
        || matches!(id, "ui.soloTextureSet" | "ui.toggleSymmetry" | "ui.toggleLazy" | "ui.brush.smaller" | "ui.brush.larger" | "file.close" | "ui.quit")
}

/// The catalog for craft-keymap in `bindings()` order. The first listed command wins a shared shortcut.
fn catalog(overrides: &Overrides, platform: Platform) -> Vec<CommandDef> {
    bindings()
        .iter()
        .map(|binding| {
            let mut command = CommandDef::new(binding.id, binding.label, Scope::app());
            if let Some(chord) = default_for(binding, platform).and_then(parse)
                && (!yields_to_saved(binding.id)
                    || (unclaimed(overrides, platform, chord)
                        // The layout also accepts + for a saved = key.
                        && (chord.key != craft_keymap::Key::Plus || unclaimed(overrides, platform, Chord::new(Mods::NONE, craft_keymap::Key::Equals)))))
            {
                command = command.with_default(craft_keymap::Binding::new(chord));
            }
            if let Some(chord) = alternate_for(binding.id)
                && unclaimed(overrides, platform, chord)
            {
                command = command.with_default(craft_keymap::Binding::new(chord));
            }

            command
        })
        .collect()
}

/// craft-keymap's text of a stored shortcut. A symbol that needs Shift is looked up without it, so
/// "Shift+Colon" is ":".
fn override_text(text: &str) -> String {
    match parse(text) {
        Some(chord) => Layout::new().resolve(&KeyInput::new(chord.mods).with_typed(chord.key)).unwrap_or(chord).to_string(),
        None => crate_text(text),
    }
}

/// The stored shortcuts as craft-keymap overrides ("" = no shortcut).
fn overrides(keymap: &Keymap) -> Overrides {
    let mut out = Overrides::new();
    for (id, text) in keymap {
        if id.starts_with("mouse.") {
            continue;
        }
        let texts = text.lines().filter(|line| button::Button::parse(line, Platform::Mac).is_none()).map(override_text).collect();

        // The shared keymap enforces its storage limits here
        let _ = out.insert(id.clone(), texts);
    }
    out
}

/// The keymap with `keymap`'s shortcuts for `platform`.
fn resolved(keymap: &Keymap, platform: Platform) -> craft_keymap::Keymap {
    let overrides = overrides(keymap);
    let commands = catalog(&overrides, platform);

    craft_keymap::Keymap::new(commands, Scopes::new(), platform).with_overrides(overrides).with_delete_keys(craft_keymap::DeleteKeys::Apart)
}

/// The resolved keymap and the dispatcher that runs it against each frame's keys.
pub struct Bindings {
    stored: Keymap,
    map: craft_keymap::Keymap,
    dispatcher: Dispatcher,
    mouse: [Vec<button::Button>; Mouse::ALL.len()],
    routing: routing::Routing,
    commands: Vec<(button::Button, &'static str)>,
    holds: [Vec<Chord>; Hold::ALL.len()],
    conflicts: OnceLock<BTreeMap<&'static str, &'static Binding>>,
}

impl Default for Bindings {
    fn default() -> Bindings {
        let stored = Keymap::new();
        let map = resolved(&stored, Platform::current());

        let holds = Hold::keys(&map);
        Bindings {
            mouse: Mouse::resolve(&stored, map.platform(), &holds[Hold::Stencil as usize]),
            routing: routing::Routing::default(),
            commands: Vec::new(),
            stored,
            holds,
            map,
            dispatcher: Dispatcher::default(),
            conflicts: OnceLock::new(),
        }
    }
}

impl Bindings {
    /// Follows the stored shortcuts and the platform; a no-op while neither changed.
    pub(crate) fn sync(&mut self, keymap: &Keymap, platform: Platform) {
        if self.stored != *keymap || self.map.platform() != platform {
            self.stored = keymap.clone();
            self.map = resolved(keymap, platform);
            self.holds = Hold::keys(&self.map);
            self.mouse = Mouse::resolve(keymap, platform, &self.holds[Hold::Stencil as usize]);
            self.commands.clear();
            for binding in bindings() {
                if let Some(text) = keymap.get(binding.id) {
                    for button in text.lines().filter_map(|key| button::Button::parse(key, platform)) {
                        if button.is_plain_left() {
                            // A previous recorder could move the only paint gesture to a command
                            if self.mouse.iter().all(|gestures| !gestures.contains(&button)) {
                                self.mouse[Mouse::Tool as usize].push(button);
                            }
                        } else {
                            self.commands.push((button, binding.id));
                        }
                    }
                }
            }
            self.conflicts.take();
        }
    }

    pub(crate) fn mouse(&self, action: Mouse, held: egui::Modifiers) -> bool {
        let platform = self.map.platform();
        let mods = Mods::from_egui(&held, platform);
        if let Some((active, mut chord)) = self.routing.active {
            // Only a plain tool drag can hand off to the camera when a modifier is pressed
            if active == Mouse::Tool && chord.key.is_none() && chord.mods.is_none() && !mods.is_none() {
                chord.button = active.spec(platform).2;
                chord.mods = mods;
                return self.mouse[action as usize].contains(&chord);
            }
            return active == action;
        }
        self.mouse[action as usize].iter().any(|button| button.key.is_none() && button.mods == mods && button.button == action.spec(platform).2)
    }

    /// A drag keeps its delivered button across a tool-to-camera handoff. When a popup
    /// receives the press first, match the viewport's unmodified button identities instead
    pub(crate) fn pan_button(&self, held: egui::Modifiers) -> Option<egui::PointerButton> {
        let platform = self.map.platform();
        if let Some((active, _)) = self.routing.active {
            return self.mouse(Mouse::Translate, held).then(|| active.spec(platform).2);
        }
        let mods = Mods::from_egui(&held, platform);
        self.mouse[Mouse::Translate as usize].iter().find(|button| button.key.is_none() && button.mods == mods).map(|button| button.button)
    }

    pub(crate) fn stencil_action(&self, shift: bool) -> Option<Mouse> {
        let (active, mut chord) = self.routing.active?;
        if matches!(active, Mouse::StencilRotate | Mouse::StencilSnap) && shift != chord.mods.shift {
            chord.mods.shift = shift;
            let other = if active == Mouse::StencilSnap { Mouse::StencilRotate } else { Mouse::StencilSnap };
            if self.mouse[other as usize].contains(&chord.normalized(self.dispatcher.layout())) {
                return Some(other);
            }
        }

        active.stencil().then_some(active)
    }

    pub(crate) fn holding(&self, hold: Hold, input: &egui::InputState) -> bool {
        self.holds[hold as usize].iter().any(|key| hold.held(*key, input, self.map.platform(), self.dispatcher.layout()))
    }

    /// Refresh browser capture from the same bindings used for dispatch.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn sync_captured(&self) {
        refresh_captured(&self.stored, self.map.platform(), || captured_alternates(&self.map));
    }

    /// The ids of the commands this frame's key presses run, in press order. The presses are
    /// removed from the input.
    pub(crate) fn dispatch(&mut self, input: &mut egui::InputState) -> Vec<String> {
        let commands = self.dispatcher.dispatch_filtered(input, &self.map, &self.routing.commands, |_| true);
        self.routing.commands.clear();
        commands
    }

    /// The id of the command a key press outside the main window runs. The press is matched as
    /// the main window's presses are.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn command_of(&self, press: &Event) -> Option<String> {
        let input = KeyInput::from_egui(press, self.map.platform())?;
        craft_keymap::Matcher::single(self.dispatcher.layout(), &self.map, &input, &Active::NONE, &[]).map(|hit| hit.command.id)
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn menu_keymap(&self) -> &craft_keymap::Keymap {
        &self.map
    }

    pub(crate) fn menu_shortcut(&self, id: &str) -> Option<String> {
        self.map.shown_chord(&CommandRef::new(id)).map(|chord| chord.display(self.map.platform()))
    }

    fn displaced_default(&self, id: &str) -> bool {
        yields_to_saved(id) && !self.stored.contains_key(id) && self.map.shown_chord(&CommandRef::new(id)).is_none()
    }

    pub(crate) fn hint(&self, id: &str) -> Option<Cow<'_, str>> {
        if self.displaced_default(id) {
            return None;
        }

        let platform = self.map.platform();
        shortcut_of_for(&self.stored, id, platform).map(|key| display_for(key, platform))
    }

    pub(crate) fn tip(&self, label: &str, id: &str) -> String {
        match self.hint(id) {
            Some(key) => format!("{label} ({key})"),
            None => label.to_owned(),
        }
    }

    /// The shortcut a press records: the chord it runs, keeping the held Ctrl and Cmd as they are.
    fn recorded(&self, press: &Event, key: Key, modifiers: Modifiers, platform: Platform) -> KeyboardShortcut {
        let chord = KeyInput::from_egui(press, platform).and_then(|input| self.dispatcher.layout().resolve(&input));
        match chord {
            Some(chord) => KeyboardShortcut::new(Modifiers { shift: chord.mods.shift, ..modifiers }, chord.to_egui_shortcut().logical_key),
            None => KeyboardShortcut::new(modifiers, key),
        }
    }

    /// Whether a Shift-only Cut or Paste, read as Shift+Delete or Shift+Insert, runs nothing.
    pub(crate) fn shift_clipboard_is_free(&self, event: &Event) -> bool {
        let key = match event {
            Event::Cut => craft_keymap::Key::Delete,
            Event::Paste(_) => craft_keymap::Key::Insert,
            _ => return false,
        };
        matches!(self.map.lookup(&Chord::new(Mods::SHIFT, key), false, &Active::NONE), Lookup::None)
    }

    /// The standalone summary includes alternate defaults.
    fn editor_text<'a>(&self, binding: &Binding, text: &'a str) -> Cow<'a, str> {
        let platform = self.map.platform();
        if self.displaced_default(binding.id) {
            return Cow::Borrowed("");
        }
        if alternate_for(binding.id).is_some() {
            let keys = self.map.bindings(&CommandRef::new(binding.id));
            if keys.len() > 1 {
                return Cow::Owned(keys.iter().map(|key| key.trigger.display(platform)).collect::<Vec<_>>().join(", "));
            }
        }
        display_for(text, platform)
    }

    /// The first conflicting action for each shortcut, computed only when an editor needs it.
    fn conflicts(&self) -> &BTreeMap<&'static str, &'static Binding> {
        self.conflicts.get_or_init(|| bindings().iter().filter_map(|binding| self.find_conflict(binding).map(|other| (binding.id, other))).collect())
    }

    fn conflict(&self, binding: &Binding) -> Option<&'static Binding> {
        self.conflicts().get(binding.id).copied()
    }

    fn find_conflict(&self, b: &Binding) -> Option<&'static Binding> {
        let clash = self.map.conflicts_with(&CommandRef::new(b.id)).into_iter().find(|c| c.kind == ConflictKind::Clash);
        if let Some(clash) = clash {
            return bindings().iter().find(|x| x.id == clash.b.0.id);
        }

        // Keep the existing reserved shortcuts for paused computation and animation
        let keys = self.map.bindings(&CommandRef::new(b.id));
        NOT_AVAILABLE_ACTIONS
            .iter()
            .map(|(_, row)| row)
            .find(|row| row.default.and_then(parse).is_some_and(|reserved| keys.iter().any(|key| key.trigger.chord == reserved)))
    }
}

/// Bind `b` to `value` ("" = no shortcut); the default is stored as no override.
pub fn rebind(keymap: &mut Keymap, b: &Binding, value: &str) {
    rebind_for(keymap, b, value, Platform::current());
}

fn rebind_for(keymap: &mut Keymap, b: &Binding, value: &str, platform: Platform) {
    if default_for(b, platform).unwrap_or("") == value {
        keymap.remove(b.id);
    } else {
        keymap.insert(b.id.to_owned(), value.to_owned());
    }
}

/// The keymap, platform and shortcuts for the web build's `keydown` listener.
static CAPTURED: std::sync::Mutex<Option<(Keymap, Platform, Vec<KeyboardShortcut>)>> = std::sync::Mutex::new(None);

/// Refresh [`captured`] from stored shortcuts for the current platform.
pub fn sync_captured(keymap: &Keymap) {
    let platform = Platform::current();
    refresh_captured(keymap, platform, || captured_alternates(&resolved(keymap, platform)));
}

const CAPTURE_ALTERNATES: [Chord; 1] = [BAKE_SHORTCUT];

fn captured_alternates(map: &craft_keymap::Keymap) -> [bool; 1] {
    CAPTURE_ALTERNATES.map(|key| !matches!(map.lookup(&key, false, &Active::NONE), Lookup::None))
}

fn refresh_captured(keymap: &Keymap, platform: Platform, alternate_bound: impl FnOnce() -> [bool; 1]) {
    let mut captured = CAPTURED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if captured.as_ref().is_some_and(|(stored, stored_platform, _)| stored == keymap && *stored_platform == platform) {
        return;
    }

    // Copy, cut and paste stay with the browser because egui reads clipboard events
    let clipboard = [Key::C, Key::V, Key::X];
    let mut keys: Vec<KeyboardShortcut> = bindings()
        .iter()
        .flat_map(|binding| keymap.get(binding.id).map(String::as_str).or_else(|| default_for(binding, platform)).unwrap_or_default().lines())
        .filter_map(parse)
        .filter(|chord| !CAPTURE_ALTERNATES.contains(&chord.effective(platform)))
        .map(|chord| chord.to_egui_shortcut())
        .filter(|shortcut| {
            let function_key = shortcut.logical_key.name().strip_prefix('F').is_some_and(|number| number.parse::<u8>().is_ok());
            let clipboard_key = shortcut.modifiers.command && !shortcut.modifiers.shift && clipboard.contains(&shortcut.logical_key);
            (shortcut.modifiers.command || shortcut.modifiers.alt || function_key) && !clipboard_key
        })
        .collect();

    // Only admitted bindings can claim the alternate for the app
    for (chord, bound) in CAPTURE_ALTERNATES.into_iter().zip(alternate_bound()) {
        if bound {
            keys.push(chord.to_egui_shortcut());
        }
    }

    log::debug!("browser shortcuts taken over: {}", keys.len());
    *captured = Some((keymap.clone(), platform, keys));
}

/// Whether a key press is one of the app's shortcuts the browser must leave alone.
pub fn captured(mods: Modifiers, key: Key) -> bool {
    let captured = CAPTURED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some((_, platform, keys)) = captured.as_ref() else { return false };

    keys.iter().filter(|shortcut| shortcut.logical_key == key).any(|shortcut| {
        // A shifted key must not take over an unrelated browser action
        if matches!(key, Key::Z | Key::B) {
            Mods::from_egui(&mods, *platform) == Mods::from_egui(&shortcut.modifiers, *platform)
        } else {
            mods.matches_logically(shortcut.modifiers)
        }
    })
}

const CAPTURE: &str = "keymap_capture";
const SHORTCUTS_WINDOW_ID: &str = "keyboard_shortcuts";
/// The binding Settings > Shortcuts waits a key combination for.
const SETTINGS_CAPTURE: &str = "settings_keymap_capture";

/// Whether the editor is waiting for a key combination (global shortcuts pause meanwhile).
pub fn capturing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<usize>(Id::unique(CAPTURE)).is_some() || d.get_temp::<capture::Capture>(Id::unique(SETTINGS_CAPTURE)).is_some())
}

/// Tests: the Shortcuts editor waits for a key combination.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn start_capture(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(Id::unique(CAPTURE), 0usize));
}

/// Settings > Shortcuts stops waiting for a key combination (another page, OK or Cancel).
pub(crate) fn stop_settings_capture(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<capture::Capture>(Id::unique(SETTINGS_CAPTURE));
        d.remove::<Option<button::Button>>(Id::unique(SETTINGS_CAPTURE).with("button"));
    });
}

/// The reference's shortcut text of `text`: `>` and `<` are the shifted Period and Comma keys.
pub fn shown(text: &str) -> Cow<'_, str> {
    display_for(text, Platform::current())
}

fn display_for(text: &str, platform: Platform) -> Cow<'_, str> {
    match text {
        "Plus" => Cow::Borrowed("+"),
        "Minus" => Cow::Borrowed("-"),
        "OpenBracket" => Cow::Borrowed("["),
        "CloseBracket" => Cow::Borrowed("]"),
        "Shift+Period" => Cow::Borrowed(">"),
        "Shift+Comma" => Cow::Borrowed("<"),
        _ if platform.is_mac() && text.contains('+') => parse(text).map_or(Cow::Borrowed(text), |key| Cow::Owned(key.display(platform))),
        _ => Cow::Borrowed(text),
    }
}

// A developer build may have no font for the Mac key symbols
fn settings_shortcut<'a>(ctx: &egui::Context, text: &'a str, platform: Platform) -> Cow<'a, str> {
    let label = display_for(text, platform);
    if platform.is_mac()
        && !label.is_ascii()
        && !ctx.fonts_mut(|fonts| fonts.has_glyphs(&egui::FontId::default(), &label))
        && let Some(chord) = parse(text)
    {
        return Cow::Owned(chord.spoken(platform));
    }

    label
}

/// Whether the shortcuts in `edited` (kept in step with the working copy) have an item that
/// shares its shortcut with another.
pub(crate) fn has_conflict(edited: &Bindings) -> bool {
    !edited.conflicts().is_empty()
}

/// Follow `keymap` with the checker of the Settings window.
pub(crate) fn follow(edited: &mut Bindings, keymap: &Keymap, ctx: &egui::Context) {
    edited.sync(keymap, craft_keymap::egui::platform(ctx));
}

/// Align labels and bindings at the same leading edge across all shortcut sections.
fn cell<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(width, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        add(ui)
    })
    .inner
}

fn action_cell(ui: &mut egui::Ui, label: &str) -> egui::Response {
    cell(ui, 300.0, |ui| ui.add(egui::Label::new(tr(label)).truncate()))
}

/// Settings > Shortcuts: actions, mouse shortcuts, held modifiers, a read-only reference and
/// "Reset all to default". An action row has its name, its shortcut in `keymap`, a pencil that
/// waits for the new key combination (Esc cancels, Delete clears the shortcut) and a warning
/// naming the other action on the same shortcut. `recorder` reads the pressed keys as the app's
/// shortcuts do; `edited` follows `keymap` to show shared shortcuts.
pub(crate) fn actions_page(ui: &mut egui::Ui, keymap: &mut Keymap, recorder: &Bindings, edited: &mut Bindings) {
    let ctx = ui.ctx().clone();
    let capture_id = Id::unique(SETTINGS_CAPTURE);
    let mut capture = if ui.is_enabled() { capture::Capture::read(&ctx, keymap, recorder, edited) } else { ctx.data(|data| data.get_temp(capture_id)) };
    follow(edited, keymap, &ctx);

    let locked_pencil = |ui: &mut egui::Ui, action: &str, reason: &str| {
        let edit = trf("Edit the shortcut of {item}", &[("item", &tr(action))]);
        ui.add_enabled_ui(false, |ui| icon_button(ui, ic::PENCIL_SIMPLE, &edit, false, 20.0)).inner.on_disabled_hover_text(tr(reason));
    };
    let locked_row = |ui: &mut egui::Ui, action: &str, binding: &str, reason: &str| {
        ui.horizontal(|ui| {
            action_cell(ui, action);
            cell(ui, 130.0, |ui| {
                ui.label(binding);
            });
            locked_pencil(ui, action, reason);
        });
    };

    crate::settings_window::section(ui, n_("ACTIONS"));
    for b in bindings() {
        for row in unavailable_before(b.id) {
            locked_row(
                ui,
                row.label,
                settings_shortcut(&ctx, default_for(row, edited.map.platform()).unwrap_or(""), edited.map.platform()).as_ref(),
                NOT_AVAILABLE,
            );
        }
        if b.id == Hold::PickLayer.binding().id {
            crate::settings_window::section(ui, n_("MOUSE SHORTCUTS"));
            for action in Mouse::ALL {
                editor::row(ui, keymap, edited, action::Action::Mouse(action), &mut capture);
            }
            crate::settings_window::section(ui, n_("MODIFIERS SHORTCUTS"));
        }
        editor::row(ui, keymap, edited, action::Action::Command(b), &mut capture);
    }

    crate::settings_window::section(ui, n_("REFERENCE"));
    ui.horizontal(|ui| {
        action_cell(ui, "Camera zoom (wheel)");
        ui.label(tr("Wheel"));
    });

    ui.add_space(12.0);
    if ui.button(tr("Reset all to default")).clicked() {
        keymap.clear();
        capture = None;
        follow(edited, keymap, &ctx);
    }

    ctx.data_mut(|d| match capture {
        Some(i) => {
            d.insert_temp(capture_id, i);
        }
        None => {
            d.remove::<capture::Capture>(capture_id);
        }
    });
}

/// The first key press this frame as a shortcut, including Escape routed to the window's cancel.
/// Keep the press's modifiers so only plain Escape cancels recording.
fn pressed(ctx: &egui::Context, bindings: &Bindings) -> Option<KeyboardShortcut> {
    let platform = craft_keymap::egui::platform(ctx);
    let press = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            Event::Key { key, pressed: true, modifiers, .. } if craft_keymap::Key::from_egui(*key).is_some() => {
                Some(bindings.recorded(e, *key, *modifiers, platform))
            }
            _ => None,
        })
    });

    press.or_else(|| {
        crate::framework::take_window_cancel(ctx).then(|| {
            let modifiers = craft_ui::runtime::keys::escape_mods(ctx).unwrap_or(Mods::NONE);

            Chord::new(modifiers, craft_keymap::Key::Escape).to_egui_shortcut()
        })
    })
}

/// The shortcut editor window.
pub fn window(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let tk = Tokens::get(ctx);
    if !app.ui.windows.shortcuts {
        ctx.data_mut(|data| data.remove::<usize>(Id::unique(CAPTURE)));
        return;
    }

    let capture_id = Id::unique(CAPTURE);
    let filter_id = Id::unique("keymap_filter");
    let mut capture: Option<usize> = ctx.data(|d| d.get_temp(capture_id));
    if crate::held_dialogs::HeldDialogs::accepts_input(ctx, SHORTCUTS_WINDOW_ID)
        && let Some(i) = capture
        && let Some(sc) = pressed(ctx, &app.bindings)
    {
        if (sc.logical_key != Key::Escape || !sc.modifiers.is_none())
            && let Some(b) = bindings().get(i)
        {
            rebind_for(&mut app.ui.keymap, b, &format_shortcut(&sc), craft_keymap::egui::platform(ctx));
        }
        capture = None;
    }

    app.bindings.sync(&app.ui.keymap, craft_keymap::egui::platform(ctx));
    let mut filter: String = ctx.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let mut open = true;
    crate::windows::window(ctx, SHORTCUTS_WINDOW_ID, tr("Keyboard Shortcuts"), &mut open).default_width(480.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(ic::MAGNIFYING_GLASS).color(tk.text_dim));
            ui.add(egui::TextEdit::singleline(&mut filter).hint_text(tr("Search commands or keys")).desired_width(300.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!app.ui.keymap.is_empty(), egui::Button::new(tr("Reset all"))).on_hover_text(tr("Restore every default shortcut")).clicked() {
                    app.ui.keymap.clear();
                }
            });
        });
        let clashes = app.bindings.conflicts().len();
        if clashes > 0 {
            ui.label(
                RichText::new(format!("{} {}", ic::WARNING, trf("{n} items share a shortcut; the first one listed wins.", &[("n", &clashes)])))
                    .color(tk.danger),
            );
        }
        ui.add_space(4.0);
        let needle = filter.to_lowercase();
        egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("keymap_grid").num_columns(3).striped(true).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                for (i, b) in bindings().iter().enumerate() {
                    for row in unavailable_before(b.id) {
                        let key = default_for(row, app.bindings.map.platform()).unwrap_or("");
                        if !needle.is_empty() && ![row.label, row.group, tr(row.label), tr(row.group), key].iter().any(|t| t.to_lowercase().contains(&needle)) {
                            continue;
                        }

                        ui.horizontal(|ui| {
                            ui.label(tr(row.label));
                            ui.label(RichText::new(tr(row.group)).size(10.5).color(tk.text_dim));
                        });
                        let button =
                            egui::Button::new(RichText::new(display_for(key, app.bindings.map.platform()).as_ref()).monospace()).min_size(vec2(130.0, 0.0));
                        ui.add_enabled(false, button).on_disabled_hover_text(tr(NOT_AVAILABLE));
                        ui.end_row();
                    }

                    let platform = app.bindings.map.platform();
                    let current = shortcut_for(&app.ui.keymap, b, platform);
                    let current_text = current.map(|key| app.bindings.editor_text(b, key));
                    if !needle.is_empty()
                        && ![b.label, b.group, tr(b.label), tr(b.group), b.id, current.unwrap_or(""), current_text.as_deref().unwrap_or("")]
                            .iter()
                            .any(|t| t.to_lowercase().contains(&needle))
                    {
                        continue;
                    }

                    ui.horizontal(|ui| {
                        ui.label(tr(b.label));
                        ui.label(RichText::new(tr(b.group)).size(10.5).color(tk.text_dim));
                    });
                    let waiting = capture == Some(i);
                    let text = if waiting { tr("Press a key...") } else { current_text.as_deref().unwrap_or("-") };
                    let key = egui::Button::new(RichText::new(text).monospace()).selected(waiting).min_size(vec2(130.0, 0.0));
                    if ui.add(key).on_hover_text(tr("Click, then press the new shortcut (Esc cancels)")).clicked() {
                        stop_settings_capture(ctx);
                        capture = if waiting { None } else { Some(i) };
                    }
                    let bound = current.is_some();
                    ui.horizontal(|ui| {
                        if let Some(other) = app.bindings.conflict(b) {
                            ui.label(RichText::new(ic::WARNING).color(tk.danger))
                                .on_hover_text(trf("Also bound to {item} ({menu})", &[("item", &tr(other.label)), ("menu", &tr(other.group))]));
                        }
                        if bound && icon_button(ui, ic::X, tr("Remove the shortcut"), false, 18.0).clicked() {
                            rebind_for(&mut app.ui.keymap, b, "", platform);
                        }
                        if app.ui.keymap.contains_key(b.id)
                            && icon_button(
                                ui,
                                ic::ARROW_COUNTER_CLOCKWISE,
                                &trf("Reset to {shortcut}", &[("shortcut", &display_for(default_for(b, platform).unwrap_or(tr("none")), platform))]),
                                false,
                                18.0,
                            )
                            .clicked()
                        {
                            app.ui.keymap.remove(b.id);
                        }
                    });
                    ui.end_row();
                }
            });
        });
        ui.add_space(4.0);
        section(ui, "keymap_nav", tr("Viewport and brush"), false, |ui| {
            fixed_gestures_grid(ui, &app.ui.keymap);
        });
    });
    app.ui.windows.shortcuts = open;
    if !open {
        capture = None;
    }
    ctx.data_mut(|d| {
        d.insert_temp(filter_id, filter);
        match capture {
            Some(i) => {
                d.insert_temp(capture_id, i);
            }
            None => {
                d.remove::<usize>(capture_id);
            }
        }
    });
}

/// The current gestures as a two-column grid (the "Viewport and brush" section of the shortcut window)
fn fixed_gestures_grid(ui: &mut egui::Ui, keymap: &Keymap) {
    egui::Grid::new("keymap_fixed").striped(true).show(ui, |ui| {
        for (k, v) in gestures(keymap, craft_keymap::egui::platform(ui.ctx())) {
            ui.label(RichText::new(k).strong());
            ui.label(v);
            ui.end_row();
        }
    });
}

/// The mouse gestures and hold keys of the viewports, as (gesture, what it does) rows for the
/// shortcut window. Use the same hold keys the viewport reads.
pub fn fixed_gestures() -> Vec<(String, String)> {
    gestures(&Keymap::new(), Platform::current())
}

fn gestures(keymap: &Keymap, platform: Platform) -> Vec<(String, String)> {
    let held = |action: Hold| {
        shortcut_of_for(keymap, action.binding().id, platform).map(|key| display_for(key, platform)).unwrap_or_else(|| Cow::Borrowed(tr("Unassigned")))
    };
    let clone = held(Hold::CloneSource);
    let mac = platform.is_mac();
    let mouse = |action: Mouse| action.describe(keymap, platform);
    let left = mouse(Mouse::Tool);
    let right = mouse(Mouse::Context);
    let mut rows = vec![
        (mouse(Mouse::Rotate), tr("Orbit").into()),
        (mouse(Mouse::SnapRotate), tr("Camera snap rotate").into()),
        (right, tr("Orbit (3D view)").into()),
        (mouse(Mouse::Translate), tr("Pan").into()),
        (tr("Wheel").into(), tr("Zoom").into()),
        (mouse(Mouse::Zoom), tr("Zoom").into()),
        (mouse(Mouse::TextureSet), tr("Select the texture set under the cursor").into()),
        (mouse(Mouse::Focus), tr("Focus on the point under the cursor").into()),
        (mouse(Mouse::Environment), tr("Turn the environment light (3D view)").into()),
        (left.clone(), tr("Paint with the current tool").into()),
        (mouse(Mouse::Line), tr("Paint a straight line from where the last stroke ended").into()),
        (mouse(Mouse::SnapLine), tr("Draw snapped straight lines").into()),
        (tr("Shift + wheel").into(), tr("Brush size").into()),
        (tr(if mac { "Command + wheel" } else { "Ctrl + wheel" }).into(), tr("Brush size (wheel up smaller, down larger)").into()),
        (mouse(Mouse::Size), tr("Brush size (left/right) and hardness (up/down)").into()),
        (mouse(Mouse::Flow), tr("Brush flow (left/right) and angle (up/down)").into()),
        (trf("Shift + {button}", &[("button", &mouse(Mouse::Size))]), tr("Brush size and hardness in fine steps").into()),
        (trf("{key} + {button}", &[("key", &clone), ("button", &left)]), tr("Clone: pick the point to copy from").into()),
        (held(Hold::IgnoreStencil).into_owned(), tr("Ignore stencil for the next brush stroke").into()),
        (held(Hold::Resume).into_owned(), tr("Continue from the previous stroke").into()),
        (tr("Click (Path tool)").into(), tr("Path: add a point; on the curve it inserts one").into()),
        (tr("LMB drag on a point (Path tool)").into(), tr("Path: move the point").into()),
        (tr("Click the first point (Path tool)").into(), tr("Path: close it (needs 3 points)").into()),
        ("Enter".into(), tr("Path: apply it with the brush").into()),
        ("Backspace".into(), tr("Path: remove the selected or last point").into()),
        ("Esc".into(), tr("Cancel the stroke").into()),
        (tr("Esc (Path tool)").into(), tr("Path: cancel it").into()),
    ];
    for action in Mouse::ALL.into_iter().filter(|action| action.stencil()) {
        rows.push((mouse(action), tr(action.spec(platform).1).into()));
    }
    if let Some(pick) = shortcut_of_for(keymap, "ui.pickLayer", platform) {
        rows.push((trf("{key} + {button}", &[("key", &display_for(pick, platform)), ("button", &left)]), tr("Select the layer under the cursor").into()));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_leaves_app_shortcuts_alone_but_keeps_the_clipboard() {
        let mut resolved = bindings_for(&Keymap::from([("file.close".into(), "Alt+W".into())]));
        resolved.sync_captured();
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        assert!(captured(Modifiers::ALT, Key::W));
        assert!(captured(Modifiers::NONE, Key::F9));
        assert!(!captured(ctrl, Key::C), "clipboard keys reach the browser");
        assert!(!captured(Modifiers::NONE, Key::M), "plain keys need no capture");

        resolved.sync(&Keymap::new(), Platform::Mac);
        resolved.sync_captured();

        let command = Modifiers::MAC_CMD | Modifiers::COMMAND;
        assert!(captured(command | Modifiers::SHIFT, Key::B));
        assert!(!captured(ctrl | Modifiers::SHIFT, Key::B), "physical Control on macOS does not run Bake");
    }

    #[test]
    fn shortcuts_round_trip_through_parse_and_format() {
        for b in bindings() {
            if let Some(s) = b.default {
                let chord = parse(s).unwrap_or_else(|| panic!("{} has an unparsable shortcut {s}", b.id));
                assert_eq!(format_shortcut(&chord.to_egui_shortcut()), s);
            }
        }
    }

    fn bindings_for(keymap: &Keymap) -> Bindings {
        let mut out = Bindings::default();
        out.sync(keymap, Platform::Windows);
        out
    }

    fn binding(id: &str) -> &'static Binding {
        bindings().iter().find(|b| b.id == id).unwrap()
    }

    #[test]
    fn tool_handoff_and_stencil_snap_follow_the_initiating_chord() {
        let mut keys = bindings_for(&Keymap::from([("mouse.tool".into(), "Alt+K+LMB\nLMB".into())]));
        let start = |action, text| (action, button::Button::parse(text, Platform::Windows).unwrap());
        keys.routing.active = Some(start(Mouse::Tool, "Alt+K+LMB"));
        assert!(keys.mouse(Mouse::Tool, Modifiers::ALT));
        assert!(!keys.mouse(Mouse::Rotate, Modifiers::ALT));
        keys.routing.active = Some(start(Mouse::Tool, "LMB"));
        assert!(keys.mouse(Mouse::Rotate, Modifiers::ALT));

        keys.routing.active = Some(start(Mouse::Tool, "RMB"));
        assert!(keys.mouse(Mouse::Rotate, Modifiers::ALT));
        assert!(!keys.mouse(Mouse::Zoom, Modifiers::ALT));

        keys.routing.active = Some(start(Mouse::StencilRotate, "S+LMB"));
        assert_eq!(keys.stencil_action(true), Some(Mouse::StencilSnap));
        keys.routing.active = Some(start(Mouse::StencilSnap, "Shift+S+LMB"));
        assert_eq!(keys.stencil_action(false), Some(Mouse::StencilRotate));
        keys.sync(&Keymap::from([("mouse.stencil.snap".into(), "K+RMB".into())]), Platform::Windows);
        keys.routing.active = Some(start(Mouse::StencilRotate, "S+LMB"));
        assert_eq!(keys.stencil_action(true), Some(Mouse::StencilRotate));
    }

    fn viewport_context() -> egui::Context {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.interact(ui.max_rect(), crate::viewport::view_3d_id(), egui::Sense::click_and_drag());
        });
        output.textures_delta.clear();
        ctx
    }

    #[test]
    fn shift_used_to_type_the_stencil_key_does_not_change_the_drag() {
        let ctx = viewport_context();
        let mut keys = bindings_for(&Keymap::from([("ui.hold.stencil".into(), "Colon".into())]));
        for (button, expected) in [(egui::PointerButton::Secondary, Mouse::StencilScale), (egui::PointerButton::Primary, Mouse::StencilRotate)] {
            let mut input = egui::RawInput::default();
            input.events = vec![
                press_at(Key::Colon, Key::Semicolon, Modifiers::SHIFT),
                Event::PointerButton { pos: egui::pos2(30.0, 30.0), button, pressed: true, modifiers: Modifiers::SHIFT },
            ];
            keys.route_buttons(&ctx, &mut input, false, 0);
            assert_eq!(keys.stencil_action(true), Some(expected));
        }
    }

    #[test]
    fn repeated_mouse_commands_stay_interleaved_with_keyboard_commands() {
        let ctx = viewport_context();
        let pos = egui::pos2(30.0, 30.0);
        let mut keys = bindings_for(&Keymap::from([("ui.mode.paint".into(), "Shift+K+MMB".into())]));
        let click = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Middle, pressed, modifiers: Modifiers::SHIFT };
        let mut input = egui::RawInput::default();
        input.events = vec![
            Event::PointerMoved(pos),
            press(Key::ShiftLeft, Modifiers::SHIFT),
            press(Key::K, Modifiers::SHIFT),
            click(true),
            click(false),
            click(true),
            click(false),
            press(Key::F10, Modifiers::NONE),
            Event::Key { key: Key::F10, physical_key: None, pressed: false, modifiers: Modifiers::NONE, repeat: false },
            click(true),
            click(false),
        ];
        keys.route_buttons(&ctx, &mut input, false, 0);
        assert_eq!(dispatched(&mut keys, input.events, Modifiers::SHIFT), ["ui.mode.paint", "ui.mode.paint", "ui.mode.render", "ui.mode.paint"]);
    }

    #[test]
    fn mac_control_round_trips_separately_from_command() {
        let physical = format_shortcut(&KeyboardShortcut::new(Modifiers::CTRL, Key::K));
        let command = format_shortcut(&KeyboardShortcut::new(Modifiers::MAC_CMD | Modifiers::COMMAND, Key::K));
        assert_ne!(display_for(&physical, Platform::Mac), display_for(&command, Platform::Mac));
        let mut keys = bindings_for(&Keymap::new());
        keys.sync(&Keymap::from([("file.save".into(), physical), ("file.open".into(), command)]), Platform::Mac);
        assert_eq!(keys.command_of(&press(Key::K, Modifiers::CTRL)).as_deref(), Some("file.save"));
        assert_eq!(keys.command_of(&press(Key::K, Modifiers::MAC_CMD | Modifiers::COMMAND)).as_deref(), Some("file.open"));
    }

    #[test]
    fn a_saved_command_displaces_the_quick_mask_default_in_dispatch_and_settings() {
        let mut keys = bindings_for(&Keymap::new());
        let invert = press(Key::I, Modifiers::NONE);
        assert_eq!(keys.command_of(&invert).as_deref(), Some("viewport.quickMask.invert"));

        keys.sync(&Keymap::from([("mask.invert".into(), "I".into())]), Platform::Windows);
        assert_eq!(keys.command_of(&invert).as_deref(), Some("mask.invert"));
        assert!(keys.editor_text(binding("viewport.quickMask.invert"), "I").is_empty());
    }

    #[test]
    fn saved_shortcuts_win_over_both_clone_modes_regardless_of_command_order() {
        for (platform, primary) in [(Platform::Mac, Modifiers::MAC_CMD | Modifiers::COMMAND), (Platform::Windows, Modifiers::CTRL | Modifiers::COMMAND)] {
            for (clone, key, modifiers) in [("tool.clone.relative", "6", Modifiers::NONE), ("tool.clone.absolute", "Ctrl+6", primary)] {
                let mut keys = Bindings::default();
                keys.sync(&Keymap::new(), platform);
                let event = press(Key::Num6, modifiers);
                assert_eq!(keys.command_of(&event).as_deref(), Some(clone));

                for saved in ["layer.flatten", "viewport.frameSelection", "camera.bookmark1"] {
                    let map = Keymap::from([("tool.clone".into(), "K".into()), (saved.into(), key.into())]);
                    keys.sync(&map, platform);

                    assert_eq!(keys.command_of(&event).as_deref(), Some(saved), "{platform:?} {key}");
                    assert!(!has_conflict(&keys), "{saved} must leave Settings usable");
                    assert!(action::Action::Command(binding(clone)).keys(&keys).is_empty());
                    assert!(keys.hint(clone).is_none());
                }
            }
        }
    }

    #[test]
    fn new_defaults_leave_saved_keys_available_without_settings_conflicts() {
        // Exercise the added defaults independently of the catalog's precedence rule
        let actions = [
            "file.close",
            "ui.quit",
            "ui.manipulator.toggle",
            "ui.manipulator.grow",
            "ui.manipulator.shrink",
            "ui.manipulator.space",
            "ui.manipulator.translate",
            "ui.manipulator.rotate",
            "ui.manipulator.scale",
            "ui.manipulator.surface",
            "ui.soloTextureSet",
            "ui.toggleSymmetry",
            "ui.toggleLazy",
            "ui.brush.smaller",
            "ui.brush.larger",
            "viewport.quickMask.toggleEdit",
            "viewport.quickMask.clear",
            "viewport.quickMask.invert",
            "ui.hold.stencil",
            "ui.hold.clone",
            "ui.hold.ignoreStencil",
            "ui.hold.resume",
            "tool.clone.relative",
            "tool.clone.absolute",
        ];
        let saved = "viewport.frameSelection";
        for platform in [Platform::Mac, Platform::Windows] {
            let mut keys = Bindings::default();
            for action in actions {
                let key = default_for(binding(action), platform).unwrap();
                keys.sync(&Keymap::from([(saved.into(), key.into())]), platform);

                assert_eq!(keys.map.holder(&parse(key).unwrap()), Some(CommandRef::new(saved)), "{action} on {platform:?}");
                assert!(keys.conflict(binding(saved)).is_none(), "{action} on {platform:?}");
                assert!(keys.hint(action).is_none(), "{action} on {platform:?}");
            }
        }
    }

    #[test]
    fn recording_close_uses_the_runtime_platform() {
        let close = binding("file.close");
        let mut keymap = Keymap::new();
        for (platform, custom, default) in [(Platform::Mac, "Ctrl+F4", "Ctrl+W"), (Platform::Windows, "Ctrl+W", "Ctrl+F4")] {
            rebind_for(&mut keymap, close, custom, platform);
            let mut keys = bindings_for(&keymap);
            keys.sync(&keymap, platform);
            assert_eq!(keys.menu_shortcut(close.id), parse(custom).map(|chord| chord.display(platform)));
            rebind_for(&mut keymap, close, default, platform);
            assert!(!keymap.contains_key(close.id));
        }
    }

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    fn press_at(key: Key, physical: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: Some(physical), pressed: true, repeat: false, modifiers }
    }

    fn dispatched(bindings: &mut Bindings, events: Vec<Event>, modifiers: Modifiers) -> Vec<String> {
        let mut input = egui::InputState::default();
        input.modifiers = modifiers;
        input.events = events;
        bindings.dispatch(&mut input)
    }

    #[test]
    fn held_layer_pick_matches_the_shifted_symbol_it_records() {
        let keys = bindings_for(&Keymap::from([("ui.pickLayer".into(), "Colon".into())]));
        let mut input = egui::InputState::default();
        input.modifiers = Modifiers::SHIFT;
        input.keys_down.insert(Key::Colon);
        assert!(keys.holding(Hold::PickLayer, &input));
    }

    #[test]
    fn a_recorded_shifted_symbol_is_the_chord_it_runs() {
        let resolved = bindings_for(&Keymap::new());
        let recorded = |key, physical, modifiers| format_shortcut(&resolved.recorded(&press_at(key, physical, modifiers), key, modifiers, Platform::Windows));
        assert_eq!(recorded(Key::Colon, Key::Semicolon, Modifiers::SHIFT), "Colon");
        // The layout needs Shift for this slash; the key at that position is not a symbol.
        assert_eq!(recorded(Key::Slash, Key::Num7, Modifiers::SHIFT), "Slash");
        assert_eq!(recorded(Key::E, Key::E, Modifiers::COMMAND | Modifiers::SHIFT), "Ctrl+Shift+E");
    }

    #[test]
    fn a_floating_panel_matches_presses_as_the_main_window_does() {
        let mut keymap = Keymap::new();
        keymap.insert("file.save".into(), "Equals".into());
        let resolved = bindings_for(&keymap);
        assert_eq!(resolved.command_of(&press(Key::Plus, Modifiers::NONE)).as_deref(), Some("file.save"), "+ stands for =");

        // A layout that types = with Shift+0: the press is both chords, and the one with Shift runs.
        keymap.insert("file.saveAs".into(), "Shift+Equals".into());
        let mut resolved = bindings_for(&keymap);
        let equals = press_at(Key::Equals, Key::Num0, Modifiers::SHIFT);
        assert_eq!(dispatched(&mut resolved, vec![equals.clone()], Modifiers::SHIFT), ["file.saveAs"]);
        assert_eq!(resolved.command_of(&equals).as_deref(), Some("file.saveAs"));
    }

    #[test]
    fn a_floating_panel_leaves_a_bound_shift_insert_to_its_binding() {
        let paste = || Event::Paste("text".into());
        let free = bindings_for(&Keymap::new());
        let event = crate::menus::forwarded_press(&free, paste(), Modifiers::SHIFT);
        assert_eq!(free.command_of(&event).as_deref(), Some("layer.paste"));
        let mut keymap = Keymap::new();
        keymap.insert("file.save".into(), "Shift+Insert".into());
        keymap.insert("file.saveAs".into(), "Shift+Delete".into());
        let bound = bindings_for(&keymap);
        let event = crate::menus::forwarded_press(&bound, paste(), Modifiers::SHIFT);
        assert_eq!(bound.command_of(&event).as_deref(), Some("file.save"));
        let event = crate::menus::forwarded_press(&bound, Event::Cut, Modifiers::SHIFT);
        assert_eq!(bound.command_of(&event).as_deref(), Some("file.saveAs"));
    }

    #[test]
    fn a_second_default_key_yields_to_the_stored_shortcuts() {
        let second_press = press(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
        let run = |keymap: &Keymap| bindings_for(keymap).command_of(&second_press);
        let mut keymap = Keymap::new();

        assert_eq!(run(&keymap).as_deref(), Some("ui.mode.bake"));

        // Another item the user put on that key keeps it, without a shared-shortcut warning
        keymap.insert("file.save".into(), "Control+Shift+B".into());
        assert_eq!(run(&keymap).as_deref(), Some("file.save"));
        assert!(bindings_for(&keymap).conflict(binding("file.save")).is_none());

        // Changing or clearing Bake replaces both of its keys
        for stored in ["F7", ""] {
            keymap = Keymap::from([("ui.mode.bake".into(), stored.into())]);
            assert_eq!(run(&keymap), None, "Bake stored as {stored:?}");
        }

        rebind(&mut keymap, binding("ui.mode.bake"), "F8");
        assert_eq!(run(&keymap).as_deref(), Some("ui.mode.bake"), "reset restores the second key");
    }

    #[test]
    fn a_shadowed_override_does_not_take_bakes_second_key() {
        let mut keymap = Keymap::from([("file.save {}".into(), "Ctrl+Shift+B".into()), ("file.save".into(), "F7".into())]);
        let mut resolved = bindings_for(&keymap);
        let second_press = press(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);

        assert_eq!(resolved.command_of(&second_press).as_deref(), Some("ui.mode.bake"));

        keymap.remove("file.save");
        resolved.sync(&keymap, Platform::Windows);

        assert_eq!(resolved.command_of(&second_press).as_deref(), Some("file.save"));
    }

    #[test]
    fn a_saved_keymap_from_before_every_command_was_bindable_still_loads() {
        let old: Keymap = serde_json::from_str(r#"{"file.save":"F5","edit.undo":"","ui.layout.3d":"Ctrl+Shift+H"}"#).unwrap();
        let control = Modifiers::CTRL | Modifiers::SHIFT;
        for (platform, primary) in [(Platform::Mac, Modifiers::MAC_CMD | Modifiers::COMMAND), (Platform::Windows, Modifiers::CTRL | Modifiers::COMMAND)] {
            let mut keys = bindings_for(&old);
            keys.sync(&old, platform);
            let mut run = |key, modifiers| dispatched(&mut keys, vec![press(key, modifiers)], modifiers);

            assert_eq!(run(Key::F5, Modifiers::NONE), ["file.save"], "{platform:?}");
            assert!(run(Key::Z, primary).is_empty(), "Undo stays cleared on {platform:?}");
            assert_eq!(run(Key::H, primary | Modifiers::SHIFT), ["ui.layout.3d"], "{platform:?}");
            if platform.is_mac() {
                assert!(run(Key::H, control).is_empty(), "a saved Ctrl is Command on macOS, not physical Control");
            }
        }
    }

    #[test]
    fn every_command_is_listed_at_most_once() {
        let mut seen = std::collections::BTreeSet::new();
        for b in bindings() {
            assert!(seen.insert(b.id), "{} appears twice", b.id);
        }
    }
}
