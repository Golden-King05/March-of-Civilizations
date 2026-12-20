//! Game controllers and joysticks.
//!
//! [`Pads`] reads every pad and stick the system has (through `gilrs`) and turns what they do into [`PadEvent`]s the
//! rest of the game understands: a button went down, a button came up, an axis moved. A pad the system knows by name
//! reports standard buttons (`South`, `LeftTrigger`, …) and standard axes; a joystick or flight stick it has no
//! layout for reports raw numbered buttons and axes instead, so those too can be bound, one by pressing the button or
//! moving the axis when the settings screen asks for it.
//!
//! No pad, or no way to read pads on this machine, is no trouble: the game simply has no pad events.

use moc_core::tr;
use std::collections::HashMap;

use gilrs::{Axis, Button, EventType, Gilrs};

/// A button on a pad or joystick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadButton {
    /// One a standard pad layout has a name for.
    Standard(Button),
    /// One of a device with no layout: its number.
    Raw(u32),
}

/// An axis (a stick, a trigger, a throttle) of a pad or joystick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadAxis {
    Standard(Axis),
    Raw(u32),
}

/// Standard buttons: the gilrs button, the name in the settings file, and what to call it on screen. The names on
/// screen are the ones on most pads: the four face buttons are A, B, X, Y by position (south, east, west, north).
const BUTTONS: &[(Button, &str, &str)] = &[
    (Button::South, "South", "A"),
    (Button::East, "East", "B"),
    (Button::West, "West", "X"),
    (Button::North, "North", "Y"),
    (Button::LeftTrigger, "LeftTrigger", "L1"),
    (Button::LeftTrigger2, "LeftTrigger2", "L2"),
    (Button::RightTrigger, "RightTrigger", "R1"),
    (Button::RightTrigger2, "RightTrigger2", "R2"),
    (Button::Select, "Select", "Back"),
    (Button::Start, "Start", "Start"),
    (Button::Mode, "Mode", "Guide"),
    (Button::LeftThumb, "LeftThumb", "L3"),
    (Button::RightThumb, "RightThumb", "R3"),
    (Button::DPadUp, "DPadUp", "D-pad up"),
    (Button::DPadDown, "DPadDown", "D-pad down"),
    (Button::DPadLeft, "DPadLeft", "D-pad left"),
    (Button::DPadRight, "DPadRight", "D-pad right"),
    (Button::C, "C", "C"),
    (Button::Z, "Z", "Z"),
];

const AXES: &[(Axis, &str, &str)] = &[
    (Axis::LeftStickX, "LeftStickX", "Left stick, sideways"),
    (Axis::LeftStickY, "LeftStickY", "Left stick, up and down"),
    (Axis::RightStickX, "RightStickX", "Right stick, sideways"),
    (Axis::RightStickY, "RightStickY", "Right stick, up and down"),
    (Axis::LeftZ, "LeftZ", "Left trigger"),
    (Axis::RightZ, "RightZ", "Right trigger"),
    (Axis::DPadX, "DPadX", "D-pad, sideways"),
    (Axis::DPadY, "DPadY", "D-pad, up and down"),
];

/// What a standard button is called on screen: the letters printed on most pads stay as they are, and the words are
/// translated.
fn button_label(label: &str) -> String {
    match label {
        "Back" => tr!("pad.back"),
        "Guide" => tr!("pad.guide"),
        "D-pad up" => tr!("pad.dpad_up"),
        "D-pad down" => tr!("pad.dpad_down"),
        "D-pad left" => tr!("pad.dpad_left"),
        "D-pad right" => tr!("pad.dpad_right"),
        other => other.to_owned(),
    }
}

/// What a standard axis is called on screen.
fn axis_label(label: &str) -> String {
    match label {
        "Left stick, sideways" => tr!("pad.left_stick_x"),
        "Left stick, up and down" => tr!("pad.left_stick_y"),
        "Right stick, sideways" => tr!("pad.right_stick_x"),
        "Right stick, up and down" => tr!("pad.right_stick_y"),
        "Left trigger" => tr!("pad.left_trigger"),
        "Right trigger" => tr!("pad.right_trigger"),
        "D-pad, sideways" => tr!("pad.dpad_x"),
        "D-pad, up and down" => tr!("pad.dpad_y"),
        other => other.to_owned(),
    }
}

impl PadButton {
    /// The name in the settings file.
    pub fn name(self) -> String {
        match self {
            PadButton::Standard(button) => BUTTONS
                .iter()
                .find(|(known, _, _)| *known == button)
                .map_or_else(|| "unknown".to_owned(), |(_, name, _)| (*name).to_owned()),
            PadButton::Raw(code) => format!("button{code}"),
        }
    }

    /// What it is called on screen.
    pub fn label(self) -> String {
        match self {
            PadButton::Standard(button) => BUTTONS
                .iter()
                .find(|(known, _, _)| *known == button)
                .map_or_else(|| "?".to_owned(), |(_, _, label)| button_label(label)),
            PadButton::Raw(code) => tr!("pad.raw_button", code = code),
        }
    }

    pub fn from_name(name: &str) -> Option<PadButton> {
        if let Some(code) = name.strip_prefix("button") {
            return code.parse().ok().map(PadButton::Raw);
        }
        BUTTONS
            .iter()
            .find(|(_, known, _)| known.eq_ignore_ascii_case(name))
            .map(|(button, _, _)| PadButton::Standard(*button))
    }
}

impl PadAxis {
    pub fn name(self) -> String {
        match self {
            PadAxis::Standard(axis) => AXES
                .iter()
                .find(|(known, _, _)| *known == axis)
                .map_or_else(|| "unknown".to_owned(), |(_, name, _)| (*name).to_owned()),
            PadAxis::Raw(code) => format!("axis{code}"),
        }
    }

    pub fn label(self) -> String {
        match self {
            PadAxis::Standard(axis) => AXES
                .iter()
                .find(|(known, _, _)| *known == axis)
                .map_or_else(|| "?".to_owned(), |(_, _, label)| axis_label(label)),
            PadAxis::Raw(code) => tr!("pad.raw_axis", code = code),
        }
    }

    pub fn from_name(name: &str) -> Option<PadAxis> {
        if let Some(code) = name.strip_prefix("axis") {
            return code.parse().ok().map(PadAxis::Raw);
        }
        AXES.iter()
            .find(|(_, known, _)| known.eq_ignore_ascii_case(name))
            .map(|(axis, _, _)| PadAxis::Standard(*axis))
    }
}

/// Something a pad did.
#[derive(Debug, Clone, PartialEq)]
pub enum PadEvent {
    Pressed(PadButton),
    Released(PadButton),
    /// An axis moved to a value from -1 to 1.
    Axis(PadAxis, f32),
    /// A pad was plugged in, by name.
    Connected(String),
    Disconnected(String),
}

/// How far a stick must be pushed before it counts, as a share of its travel. The stick rests a little off centre.
pub fn with_deadzone(value: f32, deadzone: f32) -> f32 {
    let deadzone = deadzone.clamp(0.0, 0.9);
    let size = value.abs();
    if size <= deadzone {
        0.0
    } else {
        // Rescaled, so that the response starts from nothing at the edge of the dead zone rather than jumping.
        value.signum() * (size - deadzone) / (1.0 - deadzone)
    }
}

/// The pads and joysticks of the machine.
pub struct Pads {
    gilrs: Option<Gilrs>,
    /// Where each axis last was.
    axes: HashMap<PadAxis, f32>,
    /// Which way the D-pad's axes are pushed, if the device reports a hat as axes.
    hat: (i8, i8),
}

impl Pads {
    pub fn new() -> Self {
        let gilrs = match Gilrs::new() {
            Ok(gilrs) => Some(gilrs),
            Err(gilrs::Error::NotImplemented(gilrs)) => Some(gilrs),
            Err(error) => {
                log::warn!("no game controller support: {error}");
                None
            }
        };
        Self {
            gilrs,
            axes: HashMap::new(),
            hat: (0, 0),
        }
    }

    /// The names of the pads that are plugged in.
    pub fn devices(&self) -> Vec<String> {
        self.gilrs
            .as_ref()
            .map(|gilrs| {
                gilrs
                    .gamepads()
                    .filter(|(_, pad)| pad.is_connected())
                    .map(|(_, pad)| pad.name().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Where an axis is now, from -1 to 1 (0 for one that has not moved).
    pub fn axis(&self, axis: PadAxis) -> f32 {
        self.axes.get(&axis).copied().unwrap_or(0.0)
    }

    /// Everything the pads did since the last call.
    pub fn poll(&mut self) -> Vec<PadEvent> {
        let mut events = Vec::new();
        let Some(gilrs) = &mut self.gilrs else {
            return events;
        };
        while let Some(event) = gilrs.next_event() {
            match event.event {
                EventType::ButtonPressed(button, code) => {
                    events.push(PadEvent::Pressed(button_of(button, code.into_u32())));
                }
                EventType::ButtonReleased(button, code) => {
                    events.push(PadEvent::Released(button_of(button, code.into_u32())));
                }
                EventType::AxisChanged(axis, value, code) => {
                    let id = axis_of(axis, code.into_u32());
                    self.axes.insert(id, value);
                    events.push(PadEvent::Axis(id, value));
                    // Some devices report their hat as two axes: make buttons of it, so that it can be bound.
                    match axis {
                        Axis::DPadX => {
                            let now = sign(value);
                            hat_edges(
                                &mut events,
                                self.hat.0,
                                now,
                                Button::DPadLeft,
                                Button::DPadRight,
                            );
                            self.hat.0 = now;
                        }
                        Axis::DPadY => {
                            let now = sign(value);
                            // Up is negative on most hats, as on screen.
                            hat_edges(
                                &mut events,
                                self.hat.1,
                                now,
                                Button::DPadUp,
                                Button::DPadDown,
                            );
                            self.hat.1 = now;
                        }
                        _ => {}
                    }
                }
                EventType::Connected => {
                    events.push(PadEvent::Connected(
                        gilrs.gamepad(event.id).name().to_owned(),
                    ));
                }
                EventType::Disconnected => {
                    events.push(PadEvent::Disconnected(
                        gilrs.gamepad(event.id).name().to_owned(),
                    ));
                }
                _ => {}
            }
        }
        events
    }
}

fn sign(value: f32) -> i8 {
    if value > 0.5 {
        1
    } else if value < -0.5 {
        -1
    } else {
        0
    }
}

/// The presses and releases that take a hat from `was` to `now` (negative: the first button, positive: the second).
fn hat_edges(events: &mut Vec<PadEvent>, was: i8, now: i8, negative: Button, positive: Button) {
    if was == now {
        return;
    }
    let button =
        |direction: i8| PadButton::Standard(if direction < 0 { negative } else { positive });
    if was != 0 {
        events.push(PadEvent::Released(button(was)));
    }
    if now != 0 {
        events.push(PadEvent::Pressed(button(now)));
    }
}

fn button_of(button: Button, code: u32) -> PadButton {
    if button == Button::Unknown {
        PadButton::Raw(code)
    } else {
        PadButton::Standard(button)
    }
}

fn axis_of(axis: Axis, code: u32) -> PadAxis {
    if axis == Axis::Unknown {
        PadAxis::Raw(code)
    } else {
        PadAxis::Standard(axis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_standard_button_and_axis_comes_back_by_its_name() {
        for (button, name, label) in BUTTONS {
            let pad = PadButton::Standard(*button);
            assert_eq!(pad.name(), *name);
            assert_eq!(PadButton::from_name(name), Some(pad));
            assert_eq!(pad.label(), *label);
        }
        for (axis, name, _) in AXES {
            let pad = PadAxis::Standard(*axis);
            assert_eq!(PadAxis::from_name(name), Some(pad));
            assert_eq!(pad.name(), *name);
        }
        // Names are not shared, or one would stand for two.
        let mut names: Vec<&str> = BUTTONS.iter().map(|(_, name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), BUTTONS.len());
    }

    #[test]
    fn a_joystick_with_no_layout_is_bound_by_number() {
        let button = PadButton::Raw(291);
        assert_eq!(PadButton::from_name(&button.name()), Some(button));
        assert_eq!(button.label(), "Button 291");
        let axis = PadAxis::Raw(5);
        assert_eq!(PadAxis::from_name(&axis.name()), Some(axis));
        assert_eq!(PadButton::from_name("nonsense"), None);
        assert_eq!(PadButton::from_name("buttonx"), None);
        assert_eq!(PadAxis::from_name("axis"), None);
    }

    #[test]
    fn a_stick_at_rest_does_nothing_and_a_full_push_is_full() {
        assert_eq!(with_deadzone(0.1, 0.15), 0.0);
        assert_eq!(with_deadzone(-0.15, 0.15), 0.0);
        assert!((with_deadzone(1.0, 0.15) - 1.0).abs() < 1e-6);
        assert!((with_deadzone(-1.0, 0.15) + 1.0).abs() < 1e-6);
        // Starts from nothing at the edge of the dead zone: no jump.
        assert!(with_deadzone(0.16, 0.15) < 0.02);
        // Never reverses or overshoots.
        for step in -100_i32..=100 {
            let value = with_deadzone(step as f32 / 100.0, 0.2);
            assert!((-1.0..=1.0).contains(&value));
            assert_eq!(value == 0.0, step.abs() <= 20);
        }
    }

    #[test]
    fn a_hat_reported_as_axes_makes_presses_and_releases() {
        let mut events = Vec::new();
        hat_edges(&mut events, 0, -1, Button::DPadLeft, Button::DPadRight);
        hat_edges(&mut events, -1, 1, Button::DPadLeft, Button::DPadRight);
        hat_edges(&mut events, 1, 1, Button::DPadLeft, Button::DPadRight);
        hat_edges(&mut events, 1, 0, Button::DPadLeft, Button::DPadRight);
        let left = PadButton::Standard(Button::DPadLeft);
        let right = PadButton::Standard(Button::DPadRight);
        assert_eq!(
            events,
            vec![
                PadEvent::Pressed(left),
                PadEvent::Released(left),
                PadEvent::Pressed(right),
                PadEvent::Released(right),
            ]
        );
    }

    #[test]
    fn a_machine_with_no_pads_has_no_events() {
        let mut pads = Pads::new();
        // Whatever this machine has, polling must not fail, and an axis never moved reads as centred.
        let _ = pads.poll();
        assert_eq!(pads.axis(PadAxis::Raw(9999)), 0.0);
    }
}
