//! Map navigation input: dragging, wheel zoom and keyboard panning.
//!
//! Kept apart from the event loop so the mapping from raw events to camera
//! movement is one readable unit, and so the parts that are pure arithmetic can
//! be tested.

use glam::Vec2;
use moc_render::Camera2d;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::PhysicalKey;

use crate::settings::{Bind, Keys};

/// Screen widths panned per second when holding a movement key.
const KEY_PAN_SPEED: f32 = 1.1;

/// A wheel notch reported as pixels rather than lines, divided into notches.
/// Trackpads and high-resolution wheels report pixel deltas.
const PIXELS_PER_NOTCH: f32 = 50.0;

/// How far the pointer may move between press and release and still count as a
/// click rather than a drag. A few pixels of slip is normal on a real mouse.
const CLICK_SLOP_PIXELS: f32 = 4.0;

/// Wheel notches a second while a zoom key or button is held.
const ZOOM_NOTCHES_PER_SECOND: f32 = 4.0;

/// Tracks pointer and key state between events.
#[derive(Debug)]
pub struct MapInput {
    cursor: Vec2,
    /// Set while a drag is in progress, holding the last cursor position.
    dragging_from: Option<Vec2>,
    /// Where the current press began, used to tell a click from a drag.
    pressed_at: Option<Vec2>,
    /// A completed click waiting to be consumed.
    click: Option<Vec2>,
    /// A drag begun where the pointer is would draw on the map rather than move it.
    draws: bool,
    /// Such a drag is under way.
    drawing: bool,
    pan_left: bool,
    pan_right: bool,
    pan_up: bool,
    pan_down: bool,
    /// Held zoom keys or buttons.
    zoom_in: bool,
    zoom_out: bool,
    /// How far a stick pushes the map, each way from -1 to 1 (up is positive), already past its dead zone.
    analog: Vec2,
    /// Whether Ctrl is currently held. The debug console's ctrl-click
    /// shortcut for switching country is the only thing that reads this; map
    /// navigation itself has no use for modifier keys.
    ctrl_held: bool,
    /// Which keys move the map. Set from the player's settings.
    pub keys: Keys,
    /// How fast the keys move the map, and how far a turn of the wheel zooms, as multiples of the usual.
    pub pan_speed: f32,
    pub zoom_speed: f32,
}

impl Default for MapInput {
    fn default() -> Self {
        Self {
            cursor: Vec2::ZERO,
            dragging_from: None,
            pressed_at: None,
            click: None,
            draws: false,
            drawing: false,
            pan_left: false,
            pan_right: false,
            pan_up: false,
            pan_down: false,
            zoom_in: false,
            zoom_out: false,
            analog: Vec2::ZERO,
            ctrl_held: false,
            keys: Keys::default(),
            pan_speed: 1.0,
            zoom_speed: 1.0,
        }
    }
}

impl MapInput {
    /// Clears held keys and any in-progress drag.
    ///
    /// Called when the window loses focus or the UI takes over: without it, a
    /// key held while the window loses focus would pan forever, since its
    /// release event is delivered to whoever has focus instead.
    /// Takes the pending click, if the player finished one.
    pub fn take_click(&mut self) -> Option<Vec2> {
        self.click.take()
    }

    /// Whether Ctrl was held down at the most recent modifiers update.
    pub fn ctrl_held(&self) -> bool {
        self.ctrl_held
    }

    pub fn release_all(&mut self) {
        self.dragging_from = None;
        self.drawing = false;
        self.pressed_at = None;
        self.click = None;
        self.pan_left = false;
        self.pan_right = false;
        self.pan_up = false;
        self.pan_down = false;
        self.zoom_in = false;
        self.zoom_out = false;
        self.analog = Vec2::ZERO;
        // A held Ctrl would otherwise survive a focus loss the way a held pan
        // key would, and silently arm the ctrl-click shortcut on the very
        // next ordinary click after the window regains focus.
        self.ctrl_held = false;
    }

    /// Applies a window event to the camera.
    ///
    /// `ui_has_pointer` and `ui_has_keyboard` come from the UI layer: when a
    /// menu or a text field is using the input, the map must not also act on
    /// it, or typing a save name would fly the camera across the world.
    pub fn handle_event(
        &mut self,
        event: &WindowEvent,
        camera: &mut Camera2d,
        ui_has_pointer: bool,
        ui_has_keyboard: bool,
    ) {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let position = Vec2::new(position.x as f32, position.y as f32);
                self.pointer_to(position, camera);
            }

            WindowEvent::MouseInput { state, button, .. } => {
                self.button(*button, *state, ui_has_pointer);
            }

            WindowEvent::MouseWheel { delta, .. } if !ui_has_pointer => {
                camera.zoom_at(notches_from_scroll(*delta) * self.zoom_speed, self.cursor);
            }

            // Tracked unconditionally, ignoring `ui_has_keyboard`: a menu or
            // text field consuming ordinary key presses is not a reason to
            // lose track of which modifier keys are down, and this event
            // does not itself act on anything, only sets a flag other code
            // reads later.
            WindowEvent::ModifiersChanged(modifiers) => {
                self.ctrl_held = modifiers.state().control_key();
            }

            WindowEvent::KeyboardInput { event, .. } if !ui_has_keyboard => {
                let pressed = event.state == ElementState::Pressed;
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                if let Some(bind) = self.keys.bind_for(code) {
                    self.hold(bind, pressed);
                }
            }

            // A drag that continues outside the window would otherwise keep
            // panning from a stale position when the cursor returns.
            WindowEvent::CursorLeft { .. } => {
                self.dragging_from = None;
                self.pressed_at = None;
                self.drawing = false;
            }

            _ => {}
        }
    }

    /// Where the pointer is, in the window's pixels.
    pub fn cursor(&self) -> Vec2 {
        self.cursor
    }

    /// Says whether a drag begun now would draw on the map instead of moving it.
    pub fn set_draws(&mut self, draws: bool) {
        self.draws = draws;
    }

    /// Whether a drag that draws is under way.
    pub fn drawing(&self) -> bool {
        self.drawing
    }

    /// Moves the pointer, dragging the map if a button is held. The mouse and a controller's pointer both come here.
    pub fn pointer_to(&mut self, position: Vec2, camera: &mut Camera2d) {
        if let Some(previous) = self.dragging_from
            && !self.drawing
        {
            camera.pan_pixels(position.x - previous.x, position.y - previous.y);
            self.dragging_from = Some(position);
        }
        self.cursor = position;
    }

    /// A press or release of a button at the pointer.
    pub fn button(&mut self, button: MouseButton, state: ElementState, ui_has_pointer: bool) {
        // Left drag pans, and so does middle-drag, which players used to
        // other map software reach for first.
        if !matches!(button, MouseButton::Left | MouseButton::Middle) {
            return;
        }
        match state {
            ElementState::Pressed if !ui_has_pointer => {
                self.dragging_from = Some(self.cursor);
                self.pressed_at = Some(self.cursor);
                self.drawing = self.draws && button == MouseButton::Left;
            }
            ElementState::Released => {
                // A press and release in nearly the same place is a
                // click on the map; anything further was a drag, and
                // must not also select whatever it ended over.
                if button == MouseButton::Left
                    && let Some(origin) = self.pressed_at.take()
                    && (self.cursor - origin).length() <= CLICK_SLOP_PIXELS
                {
                    self.click = Some(self.cursor);
                }
                self.dragging_from = None;
                self.drawing = false;
            }
            _ => {
                self.dragging_from = None;
                self.pressed_at = None;
                self.drawing = false;
            }
        }
    }

    /// A key, or a controller button, that moves or zooms the map is pressed or let go. Anything else is ignored.
    pub fn hold(&mut self, bind: Bind, pressed: bool) {
        match bind {
            Bind::PanLeft => self.pan_left = pressed,
            Bind::PanRight => self.pan_right = pressed,
            Bind::PanUp => self.pan_up = pressed,
            Bind::PanDown => self.pan_down = pressed,
            Bind::ZoomIn => self.zoom_in = pressed,
            Bind::ZoomOut => self.zoom_out = pressed,
            _ => {}
        }
    }

    /// How far the stick pushes the map, each way from -1 to 1 (up is positive).
    pub fn set_analog(&mut self, push: Vec2) {
        self.analog = push;
    }

    /// Applies held movement and zoom keys, and the stick, for a frame.
    pub fn update(&self, camera: &mut Camera2d, delta_seconds: f32) {
        let keys = Vec2::new(
            f32::from(self.pan_right) - f32::from(self.pan_left),
            // Screen y grows downward, and `pan_pixels` expects screen deltas.
            f32::from(self.pan_up) - f32::from(self.pan_down),
        );
        // Keys push at full strength in whatever direction they point, and the stick as far as it is pushed; both
        // together never go faster than one at full.
        // (A stick set to move the map faster than usual may go past one.)
        let push = (keys.normalize_or_zero() + self.analog)
            .clamp_length_max(self.analog.length().max(1.0));
        if push != Vec2::ZERO {
            // Panning is measured in screen widths per second, so it feels the same
            // at every zoom level rather than crawling when zoomed in.
            let distance = camera.viewport().x * KEY_PAN_SPEED * self.pan_speed * delta_seconds;
            let step = push * distance;
            camera.pan_pixels(-step.x, step.y);
        }

        let zoom = f32::from(self.zoom_in) - f32::from(self.zoom_out);
        if zoom != 0.0 {
            // About the middle of the screen: a key has no pointer to zoom towards.
            let middle = camera.viewport() / 2.0;
            camera.zoom_at(
                zoom * ZOOM_NOTCHES_PER_SECOND * self.zoom_speed * delta_seconds,
                middle,
            );
        }
    }
}

/// Converts a scroll delta into wheel notches.
fn notches_from_scroll(delta: MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, lines) => lines,
        MouseScrollDelta::PixelDelta(position) => position.y as f32 / PIXELS_PER_NOTCH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moc_geo::Bounds;
    use winit::dpi::PhysicalPosition;
    use winit::event::DeviceId;

    fn camera() -> Camera2d {
        Camera2d::new(
            Bounds {
                min: [-180.0, -90.0],
                max: [180.0, 90.0],
            },
            1920,
            1080,
        )
    }

    #[test]
    fn scroll_deltas_convert_to_notches() {
        assert_eq!(
            notches_from_scroll(MouseScrollDelta::LineDelta(0.0, 1.0)),
            1.0
        );
        assert_eq!(
            notches_from_scroll(MouseScrollDelta::LineDelta(0.0, -2.0)),
            -2.0
        );
        // A pixel-delta trackpad must not zoom fifty times faster than a wheel.
        assert_eq!(
            notches_from_scroll(MouseScrollDelta::PixelDelta(PhysicalPosition::new(
                0.0, 50.0
            ))),
            1.0
        );
    }

    #[test]
    fn held_keys_pan_in_the_direction_pressed() {
        let mut camera = camera();
        camera.zoom(5.0); // zoom in so the pan is not clamped away
        let start = camera.center();

        let mut input = MapInput {
            pan_right: true,
            ..Default::default()
        };
        input.update(&mut camera, 0.1);
        assert!(camera.center().x > start.x, "pressing right must move east");

        input.pan_right = false;
        input.pan_up = true;
        let before = camera.center();
        input.update(&mut camera, 0.1);
        assert!(camera.center().y > before.y, "pressing up must move north");
    }

    #[test]
    fn a_stick_moves_the_map_as_far_as_it_is_pushed() {
        let moved = |push: Vec2| {
            let mut camera = camera();
            camera.zoom(5.0);
            let start = camera.center();
            let mut input = MapInput::default();
            input.set_analog(push);
            input.update(&mut camera, 0.1);
            camera.center() - start
        };
        let full = moved(Vec2::new(1.0, 0.0));
        let half = moved(Vec2::new(0.5, 0.0));
        assert!(full.x > 0.0, "pushing right moves the view east");
        assert!(
            (half.x / full.x - 0.5).abs() < 0.01,
            "half the push, half the way"
        );
        assert!(
            moved(Vec2::new(0.0, 1.0)).y > 0.0,
            "pushing up moves it north"
        );
        // Past one is allowed (a stick set to be quicker), but never from the keys alone.
        assert!(moved(Vec2::new(2.0, 0.0)).x > full.x * 1.9);
    }

    #[test]
    fn a_stick_and_a_key_together_go_no_faster_than_one_at_full() {
        let mut camera_a = camera();
        camera_a.zoom(5.0);
        let mut camera_b = camera();
        camera_b.zoom(5.0);
        let start = camera_a.center();
        let mut key_only = MapInput::default();
        key_only.hold(Bind::PanRight, true);
        key_only.update(&mut camera_a, 0.1);
        let mut both = MapInput::default();
        both.hold(Bind::PanRight, true);
        both.set_analog(Vec2::new(1.0, 0.0));
        both.update(&mut camera_b, 0.1);
        let one = (camera_a.center() - start).x;
        let two = (camera_b.center() - start).x;
        assert!((one - two).abs() < 1e-4, "{one} against {two}");
    }

    #[test]
    fn held_zoom_keys_and_buttons_zoom_in_and_out() {
        let mut camera = camera();
        camera.zoom(3.0);
        let wide = camera.half_height();
        let mut input = MapInput::default();
        input.hold(Bind::ZoomIn, true);
        input.update(&mut camera, 0.2);
        assert!(camera.half_height() < wide, "zooming in shows less");
        input.hold(Bind::ZoomIn, false);
        input.hold(Bind::ZoomOut, true);
        let near = camera.half_height();
        input.update(&mut camera, 0.2);
        assert!(camera.half_height() > near, "zooming out shows more");
        // Both held: they cancel.
        input.hold(Bind::ZoomIn, true);
        let still = camera.half_height();
        input.update(&mut camera, 0.2);
        assert_eq!(camera.half_height(), still);
    }

    #[test]
    fn a_controllers_pointer_clicks_and_drags_like_the_mouse() {
        let mut camera = camera();
        let mut input = MapInput::default();
        input.pointer_to(Vec2::new(400.0, 300.0), &mut camera);
        input.button(MouseButton::Left, ElementState::Pressed, false);
        input.button(MouseButton::Left, ElementState::Released, false);
        assert_eq!(input.take_click(), Some(Vec2::new(400.0, 300.0)));

        // Moving with the button down is a drag, not a click.
        camera.zoom(5.0);
        let start = camera.center();
        input.button(MouseButton::Left, ElementState::Pressed, false);
        input.pointer_to(Vec2::new(500.0, 300.0), &mut camera);
        input.button(MouseButton::Left, ElementState::Released, false);
        assert_eq!(input.take_click(), None);
        assert_ne!(camera.center(), start);

        // A press the interface took does nothing to the map.
        input.button(MouseButton::Left, ElementState::Pressed, true);
        input.button(MouseButton::Left, ElementState::Released, true);
        assert_eq!(input.take_click(), None);
    }

    #[test]
    fn letting_go_of_everything_stops_a_stick_and_held_buttons() {
        let mut input = MapInput::default();
        input.hold(Bind::PanLeft, true);
        input.hold(Bind::ZoomIn, true);
        input.set_analog(Vec2::new(1.0, 1.0));
        input.release_all();
        let mut camera = camera();
        camera.zoom(5.0);
        let (center, half) = (camera.center(), camera.half_height());
        input.update(&mut camera, 1.0);
        assert_eq!((camera.center(), camera.half_height()), (center, half));
    }

    #[test]
    fn opposing_keys_cancel_out() {
        let mut camera = camera();
        camera.zoom(5.0);
        let start = camera.center();

        let input = MapInput {
            pan_left: true,
            pan_right: true,
            ..Default::default()
        };
        input.update(&mut camera, 0.5);
        assert_eq!(camera.center(), start);
    }

    #[test]
    fn a_drag_that_draws_leaves_the_map_where_it_is() {
        let mut camera = camera();
        camera.zoom(5.0);
        let mut input = MapInput::default();
        input.pointer_to(Vec2::new(100.0, 100.0), &mut camera);
        input.set_draws(true);
        input.button(MouseButton::Left, ElementState::Pressed, false);
        let start = camera.center();
        input.pointer_to(Vec2::new(300.0, 200.0), &mut camera);
        assert!(input.drawing());
        assert_eq!(camera.center(), start);
        input.button(MouseButton::Left, ElementState::Released, false);
        assert!(!input.drawing());
        assert!(input.take_click().is_none(), "a drag is not also a click");

        // Elsewhere a drag still moves the map.
        input.set_draws(false);
        input.button(MouseButton::Left, ElementState::Pressed, false);
        input.pointer_to(Vec2::new(100.0, 100.0), &mut camera);
        assert_ne!(camera.center(), start);
    }

    #[test]
    fn releasing_everything_stops_movement() {
        // A key held as the window loses focus never gets its release event, so
        // without this the camera would pan forever.
        let mut camera = camera();
        camera.zoom(5.0);
        let mut input = MapInput {
            pan_right: true,
            dragging_from: Some(Vec2::new(10.0, 10.0)),
            ..Default::default()
        };

        input.release_all();
        let start = camera.center();
        input.update(&mut camera, 0.5);
        assert_eq!(camera.center(), start);
        assert!(input.dragging_from.is_none());
    }

    #[test]
    fn diagonal_panning_is_not_faster_than_straight_panning() {
        let mut straight = camera();
        straight.zoom(5.0);
        let mut diagonal = straight.clone();

        let mut input = MapInput {
            pan_right: true,
            ..Default::default()
        };
        input.update(&mut straight, 0.05);

        input.pan_up = true;
        input.update(&mut diagonal, 0.05);

        let straight_distance = (straight.center() - camera().center()).length();
        let diagonal_distance = (diagonal.center() - camera().center()).length();
        assert!(
            (straight_distance - diagonal_distance).abs() < 1e-3,
            "diagonal {diagonal_distance} differs from straight {straight_distance}"
        );
    }

    #[test]
    fn the_ui_takes_priority_over_the_map() {
        let mut camera = camera();
        camera.zoom(5.0);
        let start = camera.center();
        let mut input = MapInput::default();

        // Scrolling over a menu must not zoom the map underneath it.
        let before_zoom = camera.half_height();
        input.handle_event(
            &WindowEvent::MouseWheel {
                device_id: DeviceId::dummy(),
                delta: MouseScrollDelta::LineDelta(0.0, 3.0),
                phase: winit::event::TouchPhase::Moved,
            },
            &mut camera,
            true,
            false,
        );
        assert_eq!(camera.half_height(), before_zoom);
        assert_eq!(camera.center(), start);
    }

    #[test]
    fn a_press_and_release_in_place_is_a_click() {
        let mut camera = camera();
        let mut input = MapInput::default();

        let press = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        };
        let release = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Released,
            button: MouseButton::Left,
        };
        input.handle_event(&press, &mut camera, false, false);
        input.handle_event(&release, &mut camera, false, false);
        assert!(input.take_click().is_some());
        // And it is consumed, so one press does not select twice.
        assert!(input.take_click().is_none());
    }

    #[test]
    fn a_drag_does_not_also_count_as_a_click() {
        // Panning the map must not select whatever the cursor happens to land
        // on when the button comes back up.
        let mut camera = camera();
        camera.zoom(5.0);
        let mut input = MapInput::default();

        input.handle_event(
            &WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                state: ElementState::Pressed,
                button: MouseButton::Left,
            },
            &mut camera,
            false,
            false,
        );
        input.handle_event(
            &WindowEvent::CursorMoved {
                device_id: DeviceId::dummy(),
                position: PhysicalPosition::new(200.0, 200.0),
            },
            &mut camera,
            false,
            false,
        );
        input.handle_event(
            &WindowEvent::MouseInput {
                device_id: DeviceId::dummy(),
                state: ElementState::Released,
                button: MouseButton::Left,
            },
            &mut camera,
            false,
            false,
        );
        assert!(input.take_click().is_none(), "a drag registered as a click");
    }

    #[test]
    fn dragging_only_starts_when_the_ui_is_not_using_the_pointer() {
        let mut camera = camera();
        let mut input = MapInput::default();

        let press = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        };
        input.handle_event(&press, &mut camera, true, false);
        assert!(input.dragging_from.is_none(), "drag began under the UI");

        input.handle_event(&press, &mut camera, false, false);
        assert!(
            input.dragging_from.is_some(),
            "drag did not begin on the map"
        );
    }

    #[test]
    fn ctrl_is_tracked_as_it_is_pressed_and_released() {
        let mut camera = camera();
        let mut input = MapInput::default();
        assert!(!input.ctrl_held());

        let mut state = winit::keyboard::ModifiersState::empty();
        state.insert(winit::keyboard::ModifiersState::CONTROL);
        input.handle_event(
            &WindowEvent::ModifiersChanged(state.into()),
            &mut camera,
            false,
            false,
        );
        assert!(input.ctrl_held());

        input.handle_event(
            &WindowEvent::ModifiersChanged(winit::keyboard::ModifiersState::empty().into()),
            &mut camera,
            false,
            false,
        );
        assert!(!input.ctrl_held());
    }

    #[test]
    fn ctrl_is_tracked_even_while_the_ui_holds_the_keyboard() {
        // A menu consuming ordinary key presses must not blind the shortcut
        // to whether Ctrl is down — it reads the flag, it does not act on
        // this event itself.
        let mut camera = camera();
        let mut input = MapInput::default();

        let mut state = winit::keyboard::ModifiersState::empty();
        state.insert(winit::keyboard::ModifiersState::CONTROL);
        input.handle_event(
            &WindowEvent::ModifiersChanged(state.into()),
            &mut camera,
            false,
            true,
        );
        assert!(input.ctrl_held());
    }

    #[test]
    fn releasing_everything_also_forgets_a_held_ctrl() {
        let mut camera = camera();
        let mut input = MapInput::default();
        let mut state = winit::keyboard::ModifiersState::empty();
        state.insert(winit::keyboard::ModifiersState::CONTROL);
        input.handle_event(
            &WindowEvent::ModifiersChanged(state.into()),
            &mut camera,
            false,
            false,
        );
        assert!(input.ctrl_held());

        input.release_all();
        assert!(!input.ctrl_held());
    }
}
