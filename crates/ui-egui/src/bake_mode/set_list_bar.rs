//! The Baking texture set list's bar: the Painting list's visibility menu and solo, and a menu that checks sets for the bake

use egui::Ui;
use egui_phosphor::regular as icon;
use serde_json::json;

use crate::TextureCraftApp;
use crate::i18n::{n_, tr};
use crate::layer_toolbar::{AddItem, ItemIcon, MenuIcon, Pick, menu_button};
use crate::texture_set_list::visibility_bar;
use crate::theme::Tokens;

/// Each item is one `bake.settings` call over every set, so it is one undo step and an agent can do the same
pub(super) fn set_list_bar(app: &mut TextureCraftApp, ui: &mut Ui) {
    let tokens = Tokens::get(ui.ctx());
    let sets = &app.session.doc.project.texture_sets;
    let visible: Vec<bool> = sets.iter().map(|set| set.visible).collect();
    let checked = sets.iter().filter(|set| set.bake.common.is_enabled).count();
    let count = sets.len();
    let active = app.session.ts();
    let menu = visibility_bar(app, ui, &visible, active, &tokens);

    let items = || {
        [
            (icon::CHECK_SQUARE, n_("Check All Texture Sets"), json!({"ts": "all", "enabled": true}), checked < count),
            (icon::SQUARE, n_("Uncheck All Texture Sets"), json!({"ts": "all", "enabled": false}), checked > 0),
            (icon::SWAP, n_("Invert Checked Texture Sets"), json!({"ts": "all", "invertEnabled": true}), count > 0),
        ]
        .into_iter()
        .map(|(glyph, short, params, enabled)| AddItem { icon: ItemIcon::Glyph(glyph), short, long: short, command: "bake.settings", params, enabled })
        .collect()
    };
    if let Some(Pick::Run { command, params }) = menu_button(ui, menu, tr("Texture sets to bake"), MenuIcon::Glyph(icon::LIST), tr("Bake"), items, &tokens) {
        app.run(command, params);
    }
}
