//! Retain the logical button through release, including outside the original viewport.

use super::{Bindings, Mouse, SETTINGS_CAPTURE, action::Action, button::Button, capture::Capture, route::Route};
use craft_keymap::Mods;
use egui::PointerButton::{Primary, Secondary};
use egui::{Context, Event, Id, RawInput};

#[derive(Default)]
pub(super) struct Routing {
    pressed: [Option<Route>; 3],
    pub active: Option<(Mouse, Button)>,
    // Index by pointer moves since focused widgets may consume key events before dispatch
    pub commands: Vec<(usize, &'static str)>,
    command_view: Option<Id>,
    after_edit: bool,
    after_editor_input: Option<(u64, Vec<Event>)>,
}

impl Bindings {
    /// Let the editor handle focus loss before a command can hide or replace it
    pub(crate) fn focus_clicked_view(&mut self, ctx: &Context) {
        if let Some(view) = self.routing.command_view.take() {
            ctx.memory_mut(|memory| memory.request_focus(view));
            self.routing.after_edit = true;
        }
    }

    pub(crate) fn take_editing_clicks(&mut self) -> Vec<&'static str> {
        if !std::mem::take(&mut self.routing.after_edit) {
            return Vec::new();
        }
        self.routing.commands.drain(..).map(|(_, id)| id).collect()
    }

    pub(crate) fn route_buttons(&mut self, ctx: &Context, input: &mut RawInput, blocked: bool, project: u64) {
        let platform = craft_keymap::egui::platform(ctx);
        let routing = &mut self.routing;
        if let Some((owner, mut events)) = routing.after_editor_input.take()
            && owner == project
        {
            events.append(&mut input.events);
            input.events = events;
        }

        routing.commands.clear();
        routing.command_view = None;
        routing.after_edit = false;
        if routing.pressed.iter().all(Option::is_none) {
            routing.active = None;
        }
        if !input.events.iter().any(|event| matches!(event, Event::PointerButton { .. } | Event::WindowFocused(false))) {
            return;
        }
        let mut held = ctx.input(|input| input.keys_down.clone());
        let capture_id = Id::unique(SETTINGS_CAPTURE);
        let mut recording = if blocked { ctx.data(|data| data.get_temp::<Capture>(capture_id)).filter(|capture| capture.accepts_button()) } else { None };
        let mut moves = 0;
        let mut editor_input = false;
        for (index, event) in input.events.iter_mut().enumerate() {
            match event {
                Event::PointerMoved(_) => moves += 1,
                Event::Text(_) | Event::Ime(_) | Event::Paste(_) | Event::Cut | Event::Copy => editor_input = true,
                Event::Key { key, pressed, .. } => {
                    if *pressed {
                        editor_input |= craft_keymap::Key::from_egui(*key).is_some();
                        held.insert(*key);
                    } else {
                        held.remove(key);
                    }
                }
                Event::PointerButton { button, pressed, pos, modifiers } => {
                    let Some(slot) = routing.pressed.get_mut(*button as usize) else { continue };
                    let route = if !*pressed {
                        slot.take()
                    } else {
                        // Native integrations report modifiers as both held keys and modifier flags
                        let mut keys = held.iter().copied().filter(|key| craft_keymap::Key::from_egui(*key).is_some());
                        let raw = Button { button: *button, mods: Mods::from_egui(modifiers, platform), key: keys.next() };
                        let single = keys.next().is_none();
                        let chord = raw.normalized(self.dispatcher.layout());

                        // A plain click should activate the control under it without displacing the paint tool
                        if raw.is_plain_left() && recording.is_some_and(|capture| matches!(capture.action, Action::Command(_))) {
                            ctx.data_mut(|data| data.remove::<Capture>(capture_id));
                            recording = None;
                        }

                        let route = if recording.is_some() {
                            ctx.data_mut(|data| data.insert_temp(capture_id.with("button"), (single && raw.fits()).then_some(chord)));
                            Some(Route::Consume)
                        } else if blocked || egui::Popup::is_any_open(ctx) || ctx.memory(|memory| memory.top_modal_layer().is_some()) {
                            None
                        } else if let Some(view) = [crate::viewport::view_3d_id(), crate::viewport::view_2d_id()].into_iter().find(|id| {
                            ctx.read_response(*id).is_some_and(|view| view.interact_rect.contains(*pos) && ctx.layer_id_at(*pos) == Some(view.layer_id))
                        }) {
                            if let Some((_, id)) = self.commands.iter().find(|(key, _)| single && (*key == chord || *key == raw)) {
                                // Let the editor consume earlier events before the click transfers focus
                                if editor_input && crate::framework::widget_has_keyboard(ctx) {
                                    routing.after_editor_input = Some((project, input.events.split_off(index)));
                                    ctx.request_repaint();
                                    return;
                                }

                                routing.command_view = Some(view);
                                routing.commands.push((moves, *id));
                                Some(Route::Consume)
                            } else {
                                // Unrelated held keys still allow a click with its original modifiers
                                let find = |button| {
                                    Mouse::ALL.into_iter().find(|action| self.mouse[*action as usize].contains(&button)).map(|action| (action, button))
                                };
                                routing.active = if raw.key.is_none() {
                                    find(raw)
                                } else {
                                    let exact = if single { find(chord).or_else(|| if chord != raw { find(raw) } else { None }) } else { None };
                                    exact.or_else(|| find(Button { key: None, ..raw }))
                                };
                                routing.active.map(|(action, _)| Route::View(action)).or_else(|| {
                                    // Keep unassigned primary/secondary buttons from still using the old tool
                                    (raw.mods.is_none() && matches!(raw.button, Primary | Secondary)).then_some(Route::Consume)
                                })
                            }
                        } else {
                            None
                        };
                        *slot = route;
                        route
                    };
                    match route {
                        Some(Route::View(action)) => *button = action.spec(platform).2,
                        Some(Route::Consume) => {
                            *event = Event::PointerMoved(*pos);
                            moves += 1;
                        }
                        None => {}
                    }
                }
                Event::WindowFocused(false) => {
                    routing.pressed.fill(None);
                    routing.active = None;
                    held.clear();
                }
                _ => {}
            }
        }
    }
}
