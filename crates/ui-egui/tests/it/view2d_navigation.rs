//! The 2D view navigates with the camera mouse bindings: Alt+left turns it (Alt+Shift snaps), Alt+right drags the zoom,
//! Alt+middle and Ctrl+Alt+left pan 1:1, F resets pan, zoom and rotation, and the zoom reaches the reference's limits.

use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use egui_kittest::Harness;
use texturecraft_engine::Session;
use texturecraft_engine::geom::primitives;
use texturecraft_ui_egui::TextureCraftApp;
use texturecraft_ui_egui::state::ViewLayout;

const WINDOW: egui::Vec2 = vec2(1280.0, 800.0);

/// The app showing only the 2D view, and the rect that view fills
fn app_with(session: Session) -> (Harness<'static, TextureCraftApp>, Rect) {
    let mut harness = Harness::builder()
        .with_size(WINDOW)
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    harness.state_mut().session.tool.tool = texturecraft_engine::Tool::Paint;
    harness.state_mut().ui.layout = ViewLayout::Only3D;
    harness.run_steps(4);
    let view = harness.state().viewport_rect;
    harness.state_mut().ui.layout = ViewLayout::Only2D;
    harness.run_steps(4);
    (harness, view)
}

fn app() -> (Harness<'static, TextureCraftApp>, Rect) {
    app_with(texturecraft_engine::sample_session(256, 64).unwrap())
}

/// A project with two UV tiles, 1001 and 1002
fn tiled_app() -> (Harness<'static, TextureCraftApp>, Rect) {
    app_with(Session::new_project("Tiles", primitives::udim_plane(), "builtin:udim_plane", None, 128).unwrap())
}

/// Drag with `button` and `modifiers` held from `from` by `by` in a few moves
fn drag(harness: &mut Harness<'_, TextureCraftApp>, button: PointerButton, modifiers: Modifiers, from: Pos2, by: egui::Vec2) {
    harness.event(Event::ModifiersChanged(modifiers));
    harness.hover_at(from);
    harness.run_steps(2);
    harness.event(Event::PointerButton { pos: from, button, pressed: true, modifiers });
    harness.run_steps(2);
    for step in 1..=4 {
        harness.hover_at(from + by * (step as f32 / 4.0));
        harness.run_steps(1);
    }
    harness.event(Event::PointerButton { pos: from + by, button, pressed: false, modifiers });
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run_steps(3);
}

fn wheel(delta: egui::Vec2) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }
}

fn press(harness: &mut Harness<'_, TextureCraftApp>, key: Key) {
    harness.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    harness.event(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
}

/// The base color tiles the selected layer has painted, as a check that a drag painted nothing
fn painted(harness: &Harness<'_, TextureCraftApp>) -> (Vec<String>, usize) {
    let session = &harness.state().session;
    let layer = session.selected_layer().expect("a selected layer");
    (session.history_labels(), session.doc.pixels.layer(layer, texturecraft_engine::core::Channel::BaseColor).map_or(0, |image| image.allocated_count()))
}

/// A point on the view clear of the corner buttons and the header
fn start(view: Rect) -> Pos2 {
    view.center() + vec2(40.0, 60.0)
}

#[test]
fn polygon_fill_draws_the_rotated_uv_bounds_between_the_drag_corners() {
    let (mut harness, view) = tiled_app();
    harness.state_mut().session.tool.tool = texturecraft_engine::Tool::PolygonFill;
    harness.state_mut().ui.uv_rotation = 0.6;
    let origin = view.center() - vec2(50.0, 40.0);
    let opposite = view.center() + vec2(70.0, 20.0);
    let tint = texturecraft_ui_egui::theme::Tokens::get(&harness.ctx).viewport_accent.gamma_multiply(0.15);
    harness.hover_at(origin);
    harness.run_steps(2);
    harness.event(Event::PointerButton { pos: origin, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    harness.step();

    harness.hover_at(opposite);
    harness.run_steps(2);

    let points = harness
        .output()
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Path(path) if path.fill == tint && path.closed && path.points.len() == 4 => Some(&path.points),
            _ => None,
        })
        .expect("the fill preview draws a rotated quadrilateral");
    assert!([origin, opposite].iter().all(|endpoint| points.iter().any(|point| point.distance(*endpoint) < 0.01)));
    let edge = points[1] - points[0];
    assert!(edge.x.abs() > 1.0 && edge.y.abs() > 1.0);
}

#[test]
fn alt_left_drag_turns_the_view_and_does_not_pan_or_paint() {
    let (mut harness, view) = app();
    let before = (harness.state().ui.uv_pan, harness.state().ui.uv_zoom, painted(&harness));
    assert_eq!(harness.state().ui.uv_rotation, 0.0);

    drag(&mut harness, PointerButton::Primary, Modifiers::ALT, start(view), vec2(80.0, 10.0));

    let ui = &harness.state().ui;
    assert!(ui.uv_rotation != 0.0, "the view turned");
    assert_eq!((ui.uv_pan, ui.uv_zoom, painted(&harness)), before, "no pan, no zoom, no paint");
}

#[test]
fn alt_left_drag_to_the_right_and_back_returns_to_the_start() {
    let (mut harness, view) = app();
    drag(&mut harness, PointerButton::Primary, Modifiers::ALT, start(view), vec2(80.0, 0.0));
    let turned = harness.state().ui.uv_rotation;
    assert!(turned != 0.0);
    drag(&mut harness, PointerButton::Primary, Modifiers::ALT, start(view), vec2(-80.0, 0.0));
    let ui = &harness.state().ui;
    assert!(ui.uv_rotation.min(TAU - ui.uv_rotation) < 1e-3, "back at 0: {}", ui.uv_rotation);
}

#[test]
fn alt_shift_left_drag_turns_in_quarter_steps() {
    let (mut harness, view) = app();

    // The reference: a 300 x 200 point drag gave exactly 180 degrees
    drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::SHIFT, start(view), vec2(300.0, 200.0));
    assert!((harness.state().ui.uv_rotation - std::f32::consts::PI).abs() < 1e-3, "{}", harness.state().ui.uv_rotation);
    harness.state_mut().ui.uv_rotation = 0.0;
    for by in [vec2(300.0, 200.0), vec2(-90.0, 0.0), vec2(40.0, 0.0)] {
        drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::SHIFT, start(view), by);
        let steps = harness.state().ui.uv_rotation / FRAC_PI_2;
        assert!((steps - steps.round()).abs() < 1e-3, "{by:?}: {} quarter turns", steps);
    }
}

#[test]
fn a_long_alt_shift_drag_reaches_a_half_turn() {
    let (mut harness, view) = app();
    drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::SHIFT, start(view), vec2(-400.0, 0.0));
    let steps = harness.state().ui.uv_rotation / FRAC_PI_2;
    assert!(steps.round() >= 1.0 && (steps - steps.round()).abs() < 1e-3, "turned by whole steps: {steps}");
}

#[test]
fn alt_right_drag_zooms_in_to_the_right_and_out_upwards_as_measured() {
    let (mut harness, view) = app();
    drag(&mut harness, PointerButton::Secondary, Modifiers::ALT, start(view), vec2(100.0, 0.0));
    let zoomed_in = harness.state().ui.uv_zoom;

    // The reference: 100 points right 760 -> 860 px
    assert!((zoomed_in - 860.0 / 760.0).abs() < 0.01, "right 100: {zoomed_in}");
    assert!(harness.state().properties_popup.is_none(), "no context menu");

    harness.state_mut().ui.uv_zoom = 1.0;
    drag(&mut harness, PointerButton::Secondary, Modifiers::ALT, start(view), vec2(0.0, -100.0));

    // The reference: 100 points up 760 -> 704 px
    let zoomed_out = harness.state().ui.uv_zoom;
    assert!((zoomed_out - 704.0 / 760.0).abs() < 0.01, "up 100: {zoomed_out}");
}

#[test]
fn alt_middle_and_ctrl_alt_left_pan_one_to_one_and_plain_middle_still_pans() {
    // A real Ctrl press sets both `ctrl` and `command`
    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let cases = [
        (PointerButton::Primary, Modifiers::MAC_CMD | Modifiers::COMMAND | Modifiers::ALT),
        (PointerButton::Middle, Modifiers::ALT),
        (PointerButton::Primary, Modifiers::ALT | ctrl),
        (PointerButton::Middle, Modifiers::NONE),
    ];
    for (button, modifiers) in cases {
        let (mut harness, view) = app();
        let before = painted(&harness);
        let brush = harness.state().session.tool.brush.clone();
        drag(&mut harness, button, modifiers, start(view), vec2(100.0, -40.0));
        assert_eq!(harness.state().session.tool.brush, brush, "{button:?} {modifiers:?}: the brush is left alone");
        let ui = &harness.state().ui;
        let size = harness.state().viewport_rect.size();
        let moved = vec2(ui.uv_pan[0] * size.x * 0.5, -ui.uv_pan[1] * size.y * 0.5);
        assert!((moved - vec2(100.0, -40.0)).length() < 1.5, "{button:?} {modifiers:?}: moved {moved:?}");
        assert_eq!((ui.uv_rotation, ui.uv_zoom, painted(&harness)), (0.0, 1.0, before), "{button:?} {modifiers:?}: only a pan");
    }
}

#[test]
fn the_wheel_zooms_toward_the_cursor_and_stops_at_the_reference_limits() {
    let (mut harness, view) = app();
    let at = view.center() + vec2(-200.0, -100.0);
    harness.hover_at(at);
    harness.run_steps(2);
    harness.event(wheel(vec2(0.0, 100.0)));
    harness.run_steps(3);
    let ui = &harness.state().ui;
    assert!(ui.uv_zoom > 1.0 && ui.uv_pan[0] > 0.0 && ui.uv_pan[1] < 0.0, "zoomed about the cursor: {} {:?}", ui.uv_zoom, ui.uv_pan);

    for (start_zoom, scroll, limit) in [(200.0, 400.0, 220.0), (0.01, -400.0, 0.0026)] {
        harness.state_mut().ui.uv_zoom = start_zoom;
        for _ in 0..10 {
            harness.event(wheel(vec2(0.0, scroll)));
            harness.run_steps(3);
        }
        harness.run_steps(10);
        let zoom = harness.state().ui.uv_zoom;
        assert!((zoom - limit).abs() < limit * 0.01, "stops at {limit}: {zoom}");
    }
}

#[test]
fn frame_shortcut_preserves_the_other_view_and_the_menu_frames_both() {
    use texturecraft_ui_egui::viewport::{view_2d_id, view_3d_id};

    let (mut h, _) = app();
    h.state_mut().ui.layout = ViewLayout::Split;
    for swapped in [false, true] {
        h.state_mut().ui.swap_views = swapped;
        h.run_steps(4);
        let model = h.ctx.read_response(view_3d_id()).unwrap().rect;
        let uv = h.ctx.read_response(view_2d_id()).unwrap().rect;
        let panel = egui::pos2(WINDOW.x - 40.0, model.center().y);
        assert!(!model.contains(panel) && !uv.contains(panel));
        for (at, menu, frame_model, frame_uv) in
            [(panel, false, true, true), (model.center(), true, true, true), (model.center(), false, true, false), (uv.center(), false, false, true)]
        {
            let app = h.state_mut();
            app.session.camera.distance = 42.0;
            (app.ui.uv_zoom, app.ui.uv_pan, app.ui.uv_rotation) = (7.0, [0.4, -0.3], 1.1);
            h.hover_at(at);
            h.run_steps(2);
            if menu {
                let ctx = h.ctx.clone();
                texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "viewport.frame");
                h.run_steps(2);
            } else {
                press(&mut h, Key::F);
            }
            assert_eq!(h.state().session.camera.distance != 42.0, frame_model, "3D at {at:?}");
            let ui = &h.state().ui;
            let expected = if frame_uv { (1.0, [0.0, 0.0], 0.0) } else { (7.0, [0.4, -0.3], 1.1) };
            assert_eq!((ui.uv_zoom, ui.uv_pan, ui.uv_rotation), expected, "2D at {at:?}");
        }
    }
}

#[test]
fn frame_click_uses_each_pressed_canvas_even_after_editing() {
    use texturecraft_ui_egui::viewport::{view_2d_id, view_3d_id};

    let (mut h, _) = app();
    h.state_mut().ui.layout = ViewLayout::Split;
    h.state_mut().ui.keymap.insert("viewport.frame".into(), "Shift+LMB".into());
    h.run_steps(4);
    let uv = h.ctx.read_response(view_2d_id()).unwrap().rect.center();
    let model = h.ctx.read_response(view_3d_id()).unwrap().rect.center();
    let click = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT };

    h.state_mut().session.camera.distance = 42.0;
    h.state_mut().ui.uv_zoom = 7.0;
    h.input_mut().events.extend([click(model, true), click(model, false), Event::PointerMoved(uv)]);
    h.run_steps(3);
    assert_ne!(h.state().session.camera.distance, 42.0);
    assert_eq!(h.state().ui.uv_zoom, 7.0);

    let layer = h.state().session.selected_layer().unwrap();
    h.state_mut().ui.rename = Some((layer.0, "Renamed".into()));
    h.run_steps(3);
    assert!(h.state().ui.rename.is_some());
    h.state_mut().session.camera.distance = 42.0;

    h.input_mut().events.extend([click(uv, true), click(uv, false), Event::PointerMoved(model)]);
    h.run_steps(4);
    assert!(h.state().ui.rename.is_none());
    assert_eq!(h.state().session.camera.distance, 42.0);
    assert_eq!(h.state().ui.uv_zoom, 1.0);

    h.state_mut().ui.uv_zoom = 7.0;
    h.input_mut().events.extend([click(uv, true), click(uv, false), click(model, true), click(model, false)]);
    h.run_steps(3);
    assert_ne!(h.state().session.camera.distance, 42.0);
    assert_eq!(h.state().ui.uv_zoom, 1.0);
}

fn switch_then_frame(h: &mut Harness<'_, TextureCraftApp>, switch: Key) {
    let key = |key, pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([key(switch, true), key(switch, false), key(Key::F, true), key(Key::F, false)]);
    h.run_steps(3);
}

#[test]
fn frame_after_switching_layouts_uses_the_remaining_canvas() {
    use texturecraft_ui_egui::viewport::{view_2d_id, view_3d_id};

    let (mut h, _) = app();
    for (switch, hovered, expected) in [(Key::F2, view_2d_id(), ViewLayout::Only3D), (Key::F3, view_3d_id(), ViewLayout::Only2D)] {
        h.state_mut().ui.layout = ViewLayout::Split;
        h.run_steps(4);
        let point = h.ctx.read_response(hovered).unwrap().rect.center();
        h.hover_at(point);
        h.run_steps(2);
        h.state_mut().session.camera.distance = 42.0;
        h.state_mut().ui.uv_zoom = 7.0;

        switch_then_frame(&mut h, switch);
        assert_eq!(h.state().ui.layout, expected);
        press(&mut h, Key::F1);
        assert_eq!(h.state().session.camera.distance != 42.0, expected == ViewLayout::Only3D);
        assert_eq!(h.state().ui.uv_zoom != 7.0, expected == ViewLayout::Only2D);
    }
}

#[test]
fn frame_after_switching_modes_ignores_the_previous_uv_canvas() {
    use texturecraft_ui_egui::state::Mode;

    let (mut h, _) = app();
    let uv = h.ctx.read_response(texturecraft_ui_egui::viewport::view_2d_id()).unwrap().rect.center();
    h.hover_at(uv);
    h.run_steps(2);
    h.state_mut().session.camera.distance = 42.0;
    h.state_mut().ui.uv_zoom = 7.0;

    switch_then_frame(&mut h, Key::F10);
    assert_eq!(h.state().ui.mode, Mode::Rendering);
    assert_ne!(h.state().session.camera.distance, 42.0);

    press(&mut h, Key::F9);
    assert_eq!(h.state().ui.mode, Mode::Painting);
    assert_eq!(h.state().ui.uv_zoom, 7.0);
}

#[test]
fn f_resets_pan_zoom_and_rotation() {
    let (mut harness, _) = app();
    {
        let ui = &mut harness.state_mut().ui;
        (ui.uv_zoom, ui.uv_pan, ui.uv_rotation) = (7.0, [0.4, -0.3], 1.1);
    }
    harness.run_steps(2);
    press(&mut harness, Key::F);
    let ui = &harness.state().ui;
    assert_eq!((ui.uv_zoom, ui.uv_pan, ui.uv_rotation), (1.0, [0.0, 0.0], 0.0));
}

#[test]
fn f_frames_tile_1001_in_a_uv_tile_project() {
    let (mut harness, view) = tiled_app();
    {
        let ui = &mut harness.state_mut().ui;
        (ui.uv_zoom, ui.uv_pan, ui.uv_rotation) = (0.5, [0.4, -0.3], 1.1);
    }
    harness.run_steps(2);
    press(&mut harness, Key::F);
    let ui = &harness.state().ui;
    assert_eq!(ui.uv_rotation, 0.0);

    // Two tiles side by side: tile 1001 is the left half of the atlas, so the zoom doubles and the pan moves its centre to the view's centre
    assert!((ui.uv_zoom - 2.0).abs() < 1e-3, "zoom {}", ui.uv_zoom);
    let width = view.width();
    let atlas_center_offset = ui.uv_pan[0] * width * 0.5;
    assert!(atlas_center_offset > 0.0, "the atlas moves right so that its left tile is centred: {atlas_center_offset}");
    assert!(ui.uv_pan[1].abs() < 1e-4, "no vertical move: {:?}", ui.uv_pan);
}

#[test]
fn double_click_still_resets_the_view_and_the_rotation() {
    let (mut harness, view) = app();
    {
        let ui = &mut harness.state_mut().ui;
        (ui.uv_zoom, ui.uv_pan, ui.uv_rotation) = (3.0, [0.2, 0.1], 0.8);
    }
    harness.run_steps(2);
    let at = start(view);
    harness.hover_at(at);
    harness.run_steps(2);

    // Both clicks in one frame, inside egui's double-click time
    for _ in 0..2 {
        harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        harness.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    }
    harness.run_steps(2);
    let ui = &harness.state().ui;
    assert_eq!((ui.uv_zoom, ui.uv_pan, ui.uv_rotation), (1.0, [0.0, 0.0], 0.0));
}

#[test]
fn painting_follows_the_turned_view() {
    let (mut harness, view) = app();
    harness.state_mut().ui.uv_rotation = FRAC_PI_2;
    harness.run_steps(2);
    let before = painted(&harness).1;
    drag(&mut harness, PointerButton::Primary, Modifiers::NONE, view.center(), vec2(30.0, 0.0));
    assert!(painted(&harness).1 > before, "a stroke on the turned texture still paints");
}

#[test]
fn brush_toggles_preserve_the_chosen_symmetry_axes() {
    let (mut harness, _) = app();
    harness.state_mut().session.tool.brush.symmetry.y = true;
    harness.state_mut().session.tool.brush.symmetry.enabled = false;
    press(&mut harness, Key::L);
    assert!(harness.state().session.tool.brush.symmetry.any());
    press(&mut harness, Key::L);
    let symmetry = harness.state().session.tool.brush.symmetry;
    assert!(!symmetry.any() && symmetry.y);
    press(&mut harness, Key::D);
    assert!(harness.state().session.tool.brush.lazy > 0.0);
    press(&mut harness, Key::D);
    assert_eq!(harness.state().session.tool.brush.lazy, 0.0);
}

#[test]
fn ctrl_alt_can_start_panning_during_a_primary_tool_drag_in_either_view() {
    for layout in [ViewLayout::Only2D, ViewLayout::Only3D] {
        let (mut h, view) = app();
        h.state_mut().ui.layout = layout;
        h.run_steps(4);
        let pos = start(view);
        let button = PointerButton::Primary;
        h.hover_at(pos);
        h.run_steps(2);
        h.event(Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE });
        h.run_steps(2);
        h.hover_at(pos + vec2(12.0, 0.0));
        h.run_steps(2);
        let camera = h.state().session.camera;
        let pan = h.state().ui.uv_pan;
        let modifiers = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
        h.event(Event::ModifiersChanged(modifiers));
        h.run_steps(2);
        let end = pos + vec2(80.0, 30.0);
        h.hover_at(end);
        h.run_steps(2);
        h.event(Event::PointerButton { pos: end, button, pressed: false, modifiers });
        h.run_steps(2);
        if layout == ViewLayout::Only2D {
            assert_ne!(h.state().ui.uv_pan, pan);
        } else {
            assert_ne!(h.state().session.camera.target, camera.target);
            assert_eq!(h.state().session.camera.yaw, camera.yaw);
        }
    }
}

#[test]
fn ctrl_alt_left_pans_the_3d_camera_and_neither_orbits_it_nor_adjusts_the_brush() {
    let (mut harness, _) = app();
    harness.state_mut().ui.layout = ViewLayout::Only3D;
    harness.run_steps(4);
    let view = harness.state().viewport_rect;
    let (camera, brush) = (harness.state().session.camera, harness.state().session.tool.brush.clone());

    for modifier in [Modifiers::CTRL, Modifiers::MAC_CMD] {
        let before = harness.state().session.camera;
        drag(&mut harness, PointerButton::Primary, Modifiers::ALT | Modifiers::COMMAND | modifier, start(view), vec2(80.0, 30.0));
        assert_ne!(harness.state().session.camera.target, before.target);
    }

    let after = harness.state().session.camera;
    assert!(after.target != camera.target, "the camera panned");
    assert_eq!((after.yaw, after.pitch, after.distance), (camera.yaw, camera.pitch, camera.distance), "no orbit, no zoom");
    assert_eq!(harness.state().session.tool.brush, brush, "the brush is left alone");
}

#[test]
fn f_in_baking_mode_resets_the_2d_view_that_baking_draws() {
    let (mut harness, _) = app();
    {
        let ui = &mut harness.state_mut().ui;
        (ui.uv_zoom, ui.uv_pan, ui.uv_rotation) = (7.0, [0.4, -0.3], 1.1);
        ui.mode = texturecraft_ui_egui::state::Mode::Baking;
    }
    harness.run_steps(3);
    press(&mut harness, Key::F);
    harness.state_mut().ui.mode = texturecraft_ui_egui::state::Mode::Painting;
    harness.run_steps(4);
    let ui = &harness.state().ui;
    assert_eq!((ui.uv_zoom, ui.uv_pan, ui.uv_rotation), (1.0, [0.0, 0.0], 0.0));
}

#[test]
fn on_mac_middle_drag_zooms_instead_of_panning() {
    let (mut harness, view) = app();
    harness.ctx.set_os(egui::os::OperatingSystem::Mac);
    let before = painted(&harness);
    drag(&mut harness, PointerButton::Middle, Modifiers::NONE, start(view), egui::vec2(35.0, 20.0));
    let ui = &harness.state().ui;
    assert_ne!(ui.uv_zoom, 1.0);
    assert_eq!((ui.uv_pan, painted(&harness)), ([0.0, 0.0], before));
}

#[test]
fn a_rebound_rotation_does_not_paint_or_change_the_brush() {
    let (mut harness, view) = app();
    harness.state_mut().ui.keymap.insert("mouse.rotate".into(), "Alt+Shift+MMB".into());
    let before = painted(&harness);
    let brush = harness.state().session.tool.brush.clone();

    drag(&mut harness, PointerButton::Middle, Modifiers::ALT | Modifiers::SHIFT, start(view), vec2(80.0, 0.0));

    assert_ne!(harness.state().ui.uv_rotation, 0.0);
    assert_eq!(painted(&harness), before);
    assert_eq!(harness.state().session.tool.brush, brush);
}

#[test]
fn swapping_tool_and_menu_buttons_moves_the_tool_in_the_view() {
    let (mut harness, view) = app();
    let before = painted(&harness);
    harness.state_mut().ui.keymap.insert("mouse.tool".into(), "RMB".into());
    harness.run_steps(2);
    drag(&mut harness, PointerButton::Secondary, Modifiers::NONE, start(view), vec2(35.0, 16.0));
    assert_ne!(painted(&harness), before);
}

#[test]
fn a_saved_plain_click_command_cannot_take_painting_away() {
    let (mut harness, view) = app();
    let before = painted(&harness);
    harness.state_mut().ui.keymap.insert("mouse.tool".into(), String::new());
    harness.state_mut().ui.keymap.insert("ui.hideUi".into(), "LMB".into());
    harness.run_steps(2);

    drag(&mut harness, PointerButton::Primary, Modifiers::NONE, start(view), vec2(35.0, 16.0));

    assert!(!harness.state().ui.hide_ui);
    assert_ne!(painted(&harness), before);
}
