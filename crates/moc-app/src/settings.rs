//! What the player can change about how the game runs: its graphics, its keys and a few ways it behaves.
//!
//! These are kept in `settings.txt` in the data directory, a `name = value` to a line, and read again at the next
//! start. Anything missing or unreadable stays as by default, so a file from an older version, or one that was edited
//! by hand and edited wrongly, never stops the game from opening. The look of the interface is kept apart in
//! `interface.txt` and the volumes in `audio.txt`; this is the rest.

use moc_core::tr;
use winit::keyboard::KeyCode;

use crate::pad::{PadAxis, PadButton};
use gilrs::{Axis, Button};

/// The frame rates offered as a cap, where 0 is no cap at all.
pub const FRAME_RATE_CHOICES: [u32; 9] = [0, 30, 45, 60, 75, 90, 120, 144, 240];

/// How the game is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Graphics {
    /// The most frames a second to draw, or 0 for as many as the screen will take.
    pub max_fps: u32,
    /// Wait for the screen to be ready before showing a frame, which stops tearing.
    pub vsync: bool,
    /// Fill the screen without a window around it.
    pub fullscreen: bool,
    /// How large the interface is drawn, as a multiple of its usual size.
    pub ui_scale: f32,
}

impl Default for Graphics {
    fn default() -> Self {
        Self {
            max_fps: 0,
            vsync: true,
            fullscreen: false,
            ui_scale: 1.0,
        }
    }
}

/// How the game behaves, and how quickly the map answers the hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Behaviour {
    /// Stop the clock when the window loses focus, so nothing happens while the player is elsewhere.
    pub pause_when_unfocused: bool,
    /// How fast the keys move the map, as a multiple of the usual.
    pub pan_speed: f32,
    /// How far each turn of the wheel zooms, as a multiple of the usual.
    pub zoom_speed: f32,
    /// Whether the player has said they are eighteen or older (`Some(true)`), not (`Some(false)`), or has not been
    /// asked yet (`None`). Anything for adults only is behind [`Behaviour::allows_adult_content`].
    pub adult: Option<bool>,
    /// Whether a new building of the player's follows their habits (the form of a mine they usually dig, the
    /// production methods they use most), rather than the building's default form and plain methods.
    pub assume_preferences: bool,
}

impl Behaviour {
    /// Whether 18+ content may be shown. **Every feature that has such content must ask this**: a player who has not
    /// answered counts as not an adult.
    pub fn allows_adult_content(&self) -> bool {
        self.adult == Some(true)
    }
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            pause_when_unfocused: false,
            pan_speed: 1.0,
            zoom_speed: 1.0,
            adult: None,
            assume_preferences: true,
        }
    }
}

/// A thing the keyboard can be made to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bind {
    PanLeft,
    PanRight,
    PanUp,
    PanDown,
    TogglePause,
    Faster,
    Slower,
    Speed1,
    Speed2,
    Speed3,
    Speed4,
    Speed5,
    FitWorld,
    TechScreen,
    ZoomIn,
    ZoomOut,
    /// Opens the game menu, as Escape does. Meant for a pad, which has no Escape.
    OpenMenu,
    /// Clicks where the pad's pointer is. Meant for a pad.
    Select,
}

impl Bind {
    pub const ALL: [Bind; 18] = [
        Bind::PanLeft,
        Bind::PanRight,
        Bind::PanUp,
        Bind::PanDown,
        Bind::TogglePause,
        Bind::Faster,
        Bind::Slower,
        Bind::Speed1,
        Bind::Speed2,
        Bind::Speed3,
        Bind::Speed4,
        Bind::Speed5,
        Bind::FitWorld,
        Bind::TechScreen,
        Bind::ZoomIn,
        Bind::ZoomOut,
        Bind::OpenMenu,
        Bind::Select,
    ];

    /// What it is called on the settings screen.
    pub fn label(self) -> String {
        match self {
            Bind::PanLeft => tr!("bind.pan_left"),
            Bind::PanRight => tr!("bind.pan_right"),
            Bind::PanUp => tr!("bind.pan_up"),
            Bind::PanDown => tr!("bind.pan_down"),
            Bind::TogglePause => tr!("bind.toggle_pause"),
            Bind::Faster => tr!("bind.faster"),
            Bind::Slower => tr!("bind.slower"),
            Bind::Speed1 => tr!("bind.speed1"),
            Bind::Speed2 => tr!("bind.speed2"),
            Bind::Speed3 => tr!("bind.speed3"),
            Bind::Speed4 => tr!("bind.speed4"),
            Bind::Speed5 => tr!("bind.speed5"),
            Bind::FitWorld => tr!("bind.fit_world"),
            Bind::TechScreen => tr!("bind.tech_screen"),
            Bind::ZoomIn => tr!("bind.zoom_in"),
            Bind::ZoomOut => tr!("bind.zoom_out"),
            Bind::OpenMenu => tr!("bind.open_menu"),
            Bind::Select => tr!("bind.select"),
        }
    }

    /// What it is called in the file.
    fn name(self) -> &'static str {
        match self {
            Bind::PanLeft => "pan_left",
            Bind::PanRight => "pan_right",
            Bind::PanUp => "pan_up",
            Bind::PanDown => "pan_down",
            Bind::TogglePause => "pause",
            Bind::Faster => "faster",
            Bind::Slower => "slower",
            Bind::Speed1 => "speed_1",
            Bind::Speed2 => "speed_2",
            Bind::Speed3 => "speed_3",
            Bind::Speed4 => "speed_4",
            Bind::Speed5 => "speed_5",
            Bind::FitWorld => "fit_world",
            Bind::TechScreen => "technology",
            Bind::ZoomIn => "zoom_in",
            Bind::ZoomOut => "zoom_out",
            Bind::OpenMenu => "menu",
            Bind::Select => "select",
        }
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|bind| *bind == self)
            .expect("every bind is in the list")
    }

    fn defaults(self) -> [Option<KeyCode>; 2] {
        use KeyCode::*;
        match self {
            Bind::PanLeft => [Some(KeyA), Some(ArrowLeft)],
            Bind::PanRight => [Some(KeyD), Some(ArrowRight)],
            Bind::PanUp => [Some(KeyW), Some(ArrowUp)],
            Bind::PanDown => [Some(KeyS), Some(ArrowDown)],
            Bind::TogglePause => [Some(Space), None],
            Bind::Faster => [Some(Equal), Some(NumpadAdd)],
            Bind::Slower => [Some(Minus), Some(NumpadSubtract)],
            Bind::Speed1 => [Some(Digit1), None],
            Bind::Speed2 => [Some(Digit2), None],
            Bind::Speed3 => [Some(Digit3), None],
            Bind::Speed4 => [Some(Digit4), None],
            Bind::Speed5 => [Some(Digit5), None],
            Bind::FitWorld => [Some(Home), None],
            Bind::TechScreen => [Some(KeyT), None],
            Bind::ZoomIn => [Some(KeyE), Some(PageUp)],
            Bind::ZoomOut => [Some(KeyQ), Some(PageDown)],
            // Escape is the keyboard's, and a click is the mouse's.
            Bind::OpenMenu | Bind::Select => [None, None],
        }
    }

    /// The pad button it has to begin with.
    fn pad_default(self) -> Option<PadButton> {
        let button = match self {
            Bind::PanLeft => Button::DPadLeft,
            Bind::PanRight => Button::DPadRight,
            Bind::PanUp => Button::DPadUp,
            Bind::PanDown => Button::DPadDown,
            Bind::TogglePause => Button::West,
            Bind::Faster => Button::RightTrigger,
            Bind::Slower => Button::LeftTrigger,
            Bind::FitWorld => Button::Select,
            Bind::TechScreen => Button::North,
            Bind::ZoomIn => Button::RightTrigger2,
            Bind::ZoomOut => Button::LeftTrigger2,
            Bind::OpenMenu => Button::Start,
            Bind::Select => Button::South,
            Bind::Speed1 | Bind::Speed2 | Bind::Speed3 | Bind::Speed4 | Bind::Speed5 => {
                return None;
            }
        };
        Some(PadButton::Standard(button))
    }
}

/// Which keys do what: two keys to each bind, so that the arrows and the letters can both move the map, and one
/// button of a controller or joystick.
#[derive(Debug, Clone, PartialEq)]
pub struct Keys {
    slots: [[Option<KeyCode>; 2]; Bind::ALL.len()],
    pads: [Option<PadButton>; Bind::ALL.len()],
}

impl Default for Keys {
    fn default() -> Self {
        let mut slots = [[None; 2]; Bind::ALL.len()];
        let mut pads = [None; Bind::ALL.len()];
        for bind in Bind::ALL {
            slots[bind.index()] = bind.defaults();
            pads[bind.index()] = bind.pad_default();
        }
        Self { slots, pads }
    }
}

impl Keys {
    /// The two keys of a bind.
    pub fn of(&self, bind: Bind) -> [Option<KeyCode>; 2] {
        self.slots[bind.index()]
    }

    /// What a key does, if it does anything.
    pub fn bind_for(&self, code: KeyCode) -> Option<Bind> {
        Bind::ALL
            .into_iter()
            .find(|bind| self.slots[bind.index()].contains(&Some(code)))
    }

    /// Gives a bind a key in one of its two places. A key does one thing, so it is taken from whatever else had it.
    pub fn set(&mut self, bind: Bind, slot: usize, code: KeyCode) {
        for other in &mut self.slots {
            for place in other.iter_mut() {
                if *place == Some(code) {
                    *place = None;
                }
            }
        }
        self.slots[bind.index()][slot.min(1)] = Some(code);
    }

    /// Leaves one place of a bind empty.
    pub fn clear(&mut self, bind: Bind, slot: usize) {
        self.slots[bind.index()][slot.min(1)] = None;
    }

    /// The controller button of a bind.
    pub fn pad_of(&self, bind: Bind) -> Option<PadButton> {
        self.pads[bind.index()]
    }

    /// What a controller button does, if it does anything.
    pub fn bind_for_pad(&self, button: PadButton) -> Option<Bind> {
        Bind::ALL
            .into_iter()
            .find(|bind| self.pads[bind.index()] == Some(button))
    }

    /// Gives a bind a controller button, taking it from whatever else had it.
    pub fn set_pad(&mut self, bind: Bind, button: PadButton) {
        for other in &mut self.pads {
            if *other == Some(button) {
                *other = None;
            }
        }
        self.pads[bind.index()] = Some(button);
    }

    /// Leaves the controller button of a bind empty.
    pub fn clear_pad(&mut self, bind: Bind) {
        self.pads[bind.index()] = None;
    }
}

/// What the settings screen is waiting for the player to press or move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rebind {
    /// A key, for this place of this bind.
    Key(Bind, usize),
    /// A controller or joystick button, for this bind.
    Pad(Bind),
    /// An axis, for this one of the four jobs of [`PadSettings::axes`].
    Axis(usize),
}

/// How controllers and joysticks are read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PadSettings {
    /// How far a stick must be pushed before it counts, as a share of its travel.
    pub deadzone: f32,
    /// How fast the stick moves the map, as a multiple of the usual.
    pub pan_speed: f32,
    /// How fast the stick moves the pointer, as a multiple of the usual.
    pub pointer_speed: f32,
    /// Pushing the stick up moves the map down, instead of up.
    pub invert_y: bool,
    /// The axes that move the map sideways and up and down, and the pointer sideways and up and down.
    pub axes: [PadAxis; 4],
}

impl Default for PadSettings {
    fn default() -> Self {
        Self {
            deadzone: 0.15,
            pan_speed: 1.0,
            pointer_speed: 1.0,
            invert_y: false,
            axes: [
                PadAxis::Standard(Axis::LeftStickX),
                PadAxis::Standard(Axis::LeftStickY),
                PadAxis::Standard(Axis::RightStickX),
                PadAxis::Standard(Axis::RightStickY),
            ],
        }
    }
}

impl PadSettings {
    /// What each axis is called on the screen, in the order of [`PadSettings::axes`].
    pub fn axis_name(index: usize) -> String {
        match index {
            0 => tr!("settings.axis.move_x"),
            1 => tr!("settings.axis.move_y"),
            2 => tr!("settings.axis.pointer_x"),
            _ => tr!("settings.axis.pointer_y"),
        }
    }
    pub const AXIS_KEYS: [&'static str; 4] = ["move_x", "move_y", "pointer_x", "pointer_y"];
}

/// Keys that can be given a job, with the name each has on the screen and in the file.
const KEY_NAMES: &[(KeyCode, &str)] = &[
    (KeyCode::KeyA, "A"),
    (KeyCode::KeyB, "B"),
    (KeyCode::KeyC, "C"),
    (KeyCode::KeyD, "D"),
    (KeyCode::KeyE, "E"),
    (KeyCode::KeyF, "F"),
    (KeyCode::KeyG, "G"),
    (KeyCode::KeyH, "H"),
    (KeyCode::KeyI, "I"),
    (KeyCode::KeyJ, "J"),
    (KeyCode::KeyK, "K"),
    (KeyCode::KeyL, "L"),
    (KeyCode::KeyM, "M"),
    (KeyCode::KeyN, "N"),
    (KeyCode::KeyO, "O"),
    (KeyCode::KeyP, "P"),
    (KeyCode::KeyQ, "Q"),
    (KeyCode::KeyR, "R"),
    (KeyCode::KeyS, "S"),
    (KeyCode::KeyT, "T"),
    (KeyCode::KeyU, "U"),
    (KeyCode::KeyV, "V"),
    (KeyCode::KeyW, "W"),
    (KeyCode::KeyX, "X"),
    (KeyCode::KeyY, "Y"),
    (KeyCode::KeyZ, "Z"),
    (KeyCode::Digit0, "0"),
    (KeyCode::Digit1, "1"),
    (KeyCode::Digit2, "2"),
    (KeyCode::Digit3, "3"),
    (KeyCode::Digit4, "4"),
    (KeyCode::Digit5, "5"),
    (KeyCode::Digit6, "6"),
    (KeyCode::Digit7, "7"),
    (KeyCode::Digit8, "8"),
    (KeyCode::Digit9, "9"),
    (KeyCode::Numpad0, "Num 0"),
    (KeyCode::Numpad1, "Num 1"),
    (KeyCode::Numpad2, "Num 2"),
    (KeyCode::Numpad3, "Num 3"),
    (KeyCode::Numpad4, "Num 4"),
    (KeyCode::Numpad5, "Num 5"),
    (KeyCode::Numpad6, "Num 6"),
    (KeyCode::Numpad7, "Num 7"),
    (KeyCode::Numpad8, "Num 8"),
    (KeyCode::Numpad9, "Num 9"),
    (KeyCode::NumpadAdd, "Num +"),
    (KeyCode::NumpadSubtract, "Num -"),
    (KeyCode::NumpadMultiply, "Num *"),
    (KeyCode::NumpadDivide, "Num /"),
    (KeyCode::ArrowLeft, "Left"),
    (KeyCode::ArrowRight, "Right"),
    (KeyCode::ArrowUp, "Up"),
    (KeyCode::ArrowDown, "Down"),
    (KeyCode::Space, "Space"),
    (KeyCode::Tab, "Tab"),
    (KeyCode::Enter, "Enter"),
    (KeyCode::Backspace, "Backspace"),
    (KeyCode::Home, "Home"),
    (KeyCode::End, "End"),
    (KeyCode::PageUp, "Page Up"),
    (KeyCode::PageDown, "Page Down"),
    (KeyCode::Insert, "Insert"),
    (KeyCode::Delete, "Delete"),
    (KeyCode::Equal, "="),
    (KeyCode::Minus, "-"),
    (KeyCode::Comma, ","),
    (KeyCode::Period, "."),
    (KeyCode::Slash, "/"),
    (KeyCode::Semicolon, ";"),
    (KeyCode::Quote, "'"),
    (KeyCode::BracketLeft, "["),
    (KeyCode::BracketRight, "]"),
    (KeyCode::Backslash, "\\"),
    (KeyCode::F1, "F1"),
    (KeyCode::F2, "F2"),
    (KeyCode::F3, "F3"),
    (KeyCode::F4, "F4"),
    (KeyCode::F5, "F5"),
    (KeyCode::F6, "F6"),
    (KeyCode::F7, "F7"),
    (KeyCode::F8, "F8"),
    (KeyCode::F9, "F9"),
    (KeyCode::F10, "F10"),
    (KeyCode::F12, "F12"),
];

/// What a key is called, or `None` for one that cannot be given a job (Escape and the backquote are the game's own,
/// and the modifiers are not keys one presses alone).
pub fn key_name(code: KeyCode) -> Option<&'static str> {
    KEY_NAMES
        .iter()
        .find(|(key, _)| *key == code)
        .map(|(_, name)| *name)
}

/// What a key is called on screen, in the language in use. The keys with a name of their own (Space, Enter, the arrows)
/// have it translated; a letter, a digit, a function key or a sign is as it is printed on the key.
pub fn key_label(code: KeyCode) -> Option<String> {
    let name = key_name(code)?;
    let id = match name {
        "Left" => "key.left",           // no-tr: a key token or file format
        "Right" => "key.right",         // no-tr: a key token or file format
        "Up" => "key.up",               // no-tr: a key token or file format
        "Down" => "key.down",           // no-tr: a key token or file format
        "Space" => "key.space",         // no-tr: a key token or file format
        "Tab" => "key.tab",             // no-tr: a key token or file format
        "Enter" => "key.enter",         // no-tr: a key token or file format
        "Backspace" => "key.backspace", // no-tr: a key token or file format
        "Home" => "key.home",           // no-tr: a key token or file format
        "End" => "key.end",             // no-tr: a key token or file format
        "Page Up" => "key.page_up",     // no-tr: a key token or file format
        "Page Down" => "key.page_down", // no-tr: a key token or file format
        "Insert" => "key.insert",       // no-tr: a key token or file format
        "Delete" => "key.delete",       // no-tr: a key token or file format
        _ => {
            return Some(match name.strip_prefix("Num ") {
                // no-tr: a key token or file format
                Some(rest) => tr!("key.numpad", key = rest),
                None => name.to_owned(),
            });
        }
    };
    Some(match id {
        "key.left" => tr!("key.left"),
        "key.right" => tr!("key.right"),
        "key.up" => tr!("key.up"),
        "key.down" => tr!("key.down"),
        "key.space" => tr!("key.space"),
        "key.tab" => tr!("key.tab"),
        "key.enter" => tr!("key.enter"),
        "key.backspace" => tr!("key.backspace"),
        "key.home" => tr!("key.home"),
        "key.end" => tr!("key.end"),
        "key.page_up" => tr!("key.page_up"),
        "key.page_down" => tr!("key.page_down"),
        "key.insert" => tr!("key.insert"),
        _ => tr!("key.delete"),
    })
}

/// The key a name stands for.
pub fn key_from_name(name: &str) -> Option<KeyCode> {
    KEY_NAMES
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(name))
        .map(|(key, _)| *key)
}

/// Everything in the settings file.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub graphics: Graphics,
    pub behaviour: Behaviour,
    pub keys: Keys,
    pub pad: PadSettings,
    /// The language the game is shown in: its code (`en`, `de`, ...), as in `assets/lang/languages.tsv`.
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            graphics: Graphics::default(),
            behaviour: Behaviour::default(),
            keys: Keys::default(),
            pad: PadSettings::default(),
            language: moc_core::i18n::ENGLISH.to_owned(),
        }
    }
}

impl Settings {
    /// Reads what was saved. Lines it does not understand are passed over.
    pub fn parse(text: &str) -> Settings {
        let mut settings = Settings::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            let number = value.parse::<f32>().ok();
            let flag = match value {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            };
            match name {
                "max_fps" => {
                    if let Some(fps) = value
                        .parse::<u32>()
                        .ok()
                        .filter(|fps| *fps == 0 || *fps >= 10)
                    {
                        settings.graphics.max_fps = fps.min(1000);
                    }
                }
                "vsync" => settings.graphics.vsync = flag.unwrap_or(settings.graphics.vsync),
                "fullscreen" => {
                    settings.graphics.fullscreen = flag.unwrap_or(settings.graphics.fullscreen)
                }
                "ui_scale" => {
                    if let Some(scale) = number {
                        settings.graphics.ui_scale = scale.clamp(0.75, 2.0);
                    }
                }
                "pause_when_unfocused" => {
                    settings.behaviour.pause_when_unfocused =
                        flag.unwrap_or(settings.behaviour.pause_when_unfocused)
                }
                "assume_preferences" => {
                    settings.behaviour.assume_preferences =
                        flag.unwrap_or(settings.behaviour.assume_preferences)
                }
                "pad.deadzone" => {
                    if let Some(deadzone) = number {
                        settings.pad.deadzone = deadzone.clamp(0.0, 0.8);
                    }
                }
                "pad.pan_speed" => {
                    if let Some(speed) = number {
                        settings.pad.pan_speed = speed.clamp(0.25, 3.0);
                    }
                }
                "pad.pointer_speed" => {
                    if let Some(speed) = number {
                        settings.pad.pointer_speed = speed.clamp(0.25, 3.0);
                    }
                }
                "pad.invert_y" => settings.pad.invert_y = flag.unwrap_or(settings.pad.invert_y),
                "language" => {
                    if !value.is_empty() {
                        settings.language = value.to_owned();
                    }
                }
                "adult" => {
                    settings.behaviour.adult = match value {
                        "yes" => Some(true),
                        "no" => Some(false),
                        _ => None,
                    }
                }
                "pan_speed" => {
                    if let Some(speed) = number {
                        settings.behaviour.pan_speed = speed.clamp(0.25, 3.0);
                    }
                }
                "zoom_speed" => {
                    if let Some(speed) = number {
                        settings.behaviour.zoom_speed = speed.clamp(0.25, 3.0);
                    }
                }
                other => {
                    if let Some(index) = other
                        .strip_prefix("pad.axis.")
                        .and_then(|name| PadSettings::AXIS_KEYS.iter().position(|key| *key == name))
                    {
                        if let Some(axis) = PadAxis::from_name(value) {
                            settings.pad.axes[index] = axis;
                        }
                    } else if let Some(bind) = other
                        .strip_prefix("key.")
                        .and_then(|name| Bind::ALL.into_iter().find(|bind| bind.name() == name))
                    {
                        let mut places = value.split(',').map(str::trim);
                        let mut slots = [None; 2];
                        for slot in &mut slots {
                            *slot = places.next().and_then(key_from_name);
                        }
                        // Taken whole: a key left out of the file is a key the player cleared.
                        settings.keys.slots[bind.index()] = slots;
                        // The controller button is the third place; a file without one keeps the usual.
                        if let Some(third) = places.next() {
                            settings.keys.pads[bind.index()] = PadButton::from_name(third);
                        }
                    }
                }
            }
        }
        settings
    }

    pub fn to_text(&self) -> String {
        let on = |flag: bool| if flag { "on" } else { "off" };
        let mut text = format!(
            "max_fps = {}\nvsync = {}\nfullscreen = {}\nui_scale = {:.2}\n\
             pause_when_unfocused = {}\nassume_preferences = {}\npan_speed = {:.2}\nzoom_speed = {:.2}\n",
            self.graphics.max_fps,
            on(self.graphics.vsync),
            on(self.graphics.fullscreen),
            self.graphics.ui_scale,
            on(self.behaviour.pause_when_unfocused),
            on(self.behaviour.assume_preferences),
            self.behaviour.pan_speed,
            self.behaviour.zoom_speed,
        );
        text.push_str(&format!(
            "pad.deadzone = {:.2}\npad.pan_speed = {:.2}\npad.pointer_speed = {:.2}\npad.invert_y = {}\n", // no-tr: a key token or file format
            self.pad.deadzone,
            self.pad.pan_speed,
            self.pad.pointer_speed,
            on(self.pad.invert_y),
        ));
        for (key, axis) in PadSettings::AXIS_KEYS.iter().zip(self.pad.axes) {
            text.push_str(&format!("pad.axis.{key} = {}\n", axis.name())); // no-tr: a key token or file format
        }
        text.push_str(&format!("language = {}\n", self.language)); // no-tr: a key token or file format
        match self.behaviour.adult {
            Some(true) => text.push_str("adult = yes\n"), // no-tr: a key token or file format
            Some(false) => text.push_str("adult = no\n"), // no-tr: a key token or file format
            None => {}
        }
        for bind in Bind::ALL {
            let names: Vec<&str> = self
                .keys
                .of(bind)
                .iter()
                .map(|key| key.and_then(key_name).unwrap_or("none"))
                .collect();
            let pad = self
                .keys
                .pad_of(bind)
                .map_or_else(|| "none".to_owned(), PadButton::name);
            text.push_str(&format!(
                "key.{} = {}, {pad}\n", // no-tr: a key token or file format
                bind.name(),
                names.join(", ")
            ));
        }
        text
    }

    fn file() -> Option<std::path::PathBuf> {
        moc_core::data_root().map(|root| root.join("settings.txt"))
    }

    /// Reads what is saved in the player's data directory, if anything is.
    pub fn load() -> Settings {
        Self::file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Settings::default, |text| Settings::parse(&text))
    }

    /// Saves it. A failure to is not worth interrupting the game for.
    pub fn save(&self) {
        if let Some(path) = Self::file() {
            if let Some(directory) = path.parent() {
                let _ = std::fs::create_dir_all(directory);
            }
            let _ = std::fs::write(path, self.to_text());
        }
    }
}

/// When the next frame may begin, given when the last one did and the most frames a second to draw. `None` means it
/// may begin at once.
pub fn next_frame_at(
    last_start: std::time::Instant,
    max_fps: u32,
    now: std::time::Instant,
) -> Option<std::time::Instant> {
    if max_fps == 0 {
        return None;
    }
    let due = last_start + std::time::Duration::from_secs_f64(1.0 / f64::from(max_fps));
    (due > now).then_some(due)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn what_is_saved_is_read_back_whole() {
        let mut settings = Settings::default();
        settings.graphics = Graphics {
            max_fps: 144,
            vsync: false,
            fullscreen: true,
            ui_scale: 1.25,
        };
        settings.behaviour = Behaviour {
            pause_when_unfocused: true,
            pan_speed: 1.5,
            zoom_speed: 0.5,
            adult: Some(true),
            assume_preferences: false,
        };
        settings.language = "pt-br".to_owned();
        settings.keys.set(Bind::TogglePause, 0, KeyCode::KeyP);
        settings.keys.clear(Bind::PanLeft, 1);
        settings.keys.set_pad(Bind::TogglePause, PadButton::Raw(7));
        settings.keys.clear_pad(Bind::Faster);
        settings.pad = PadSettings {
            deadzone: 0.3,
            pan_speed: 2.0,
            pointer_speed: 0.5,
            invert_y: true,
            axes: [
                PadAxis::Raw(2),
                PadAxis::Raw(3),
                PadAxis::Standard(Axis::RightStickY),
                PadAxis::Standard(Axis::LeftZ),
            ],
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn nothing_saved_means_the_defaults() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(
            Settings::parse("nonsense\nvsync = maybe\nmax_fps = x"),
            Settings::default()
        );
    }

    #[test]
    fn values_out_of_range_are_brought_in() {
        let read = Settings::parse("ui_scale = 9\npan_speed = 0\nmax_fps = 3\nmax_fps = 100000");
        assert_eq!(read.graphics.ui_scale, 2.0);
        assert_eq!(read.behaviour.pan_speed, 0.25);
        // Three frames a second is not a game; a cap beyond what a screen can show is held to a thousand.
        assert_eq!(read.graphics.max_fps, 1000);
    }

    #[test]
    fn a_key_does_one_thing() {
        let mut keys = Keys::default();
        assert_eq!(keys.bind_for(KeyCode::Space), Some(Bind::TogglePause));
        keys.set(Bind::TechScreen, 0, KeyCode::Space);
        assert_eq!(keys.bind_for(KeyCode::Space), Some(Bind::TechScreen));
        assert_eq!(
            keys.of(Bind::TogglePause),
            [None, None],
            "taken from the old job"
        );
        keys.clear(Bind::TechScreen, 0);
        assert_eq!(keys.bind_for(KeyCode::Space), None);
    }

    #[test]
    fn the_default_keys_are_the_ones_the_game_has_always_had() {
        let keys = Keys::default();
        for (code, bind) in [
            (KeyCode::KeyA, Bind::PanLeft),
            (KeyCode::ArrowDown, Bind::PanDown),
            (KeyCode::Equal, Bind::Faster),
            (KeyCode::NumpadSubtract, Bind::Slower),
            (KeyCode::Digit3, Bind::Speed3),
            (KeyCode::Home, Bind::FitWorld),
            (KeyCode::KeyT, Bind::TechScreen),
        ] {
            assert_eq!(keys.bind_for(code), Some(bind));
        }
    }

    #[test]
    fn every_key_in_the_table_has_one_name_and_comes_back_by_it() {
        for (code, name) in KEY_NAMES {
            assert_eq!(key_from_name(name), Some(*code), "{name}");
            assert_eq!(key_name(*code), Some(*name));
        }
        assert_eq!(key_name(KeyCode::Escape), None, "Escape is the game's own");
        assert_eq!(
            key_name(KeyCode::Backquote),
            None,
            "so is the console's key"
        );
        // No two keys share a name.
        let mut names: Vec<&str> = KEY_NAMES.iter().map(|(_, name)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KEY_NAMES.len());
    }

    #[test]
    fn a_controller_button_does_one_thing_too() {
        let mut keys = Keys::default();
        let south = PadButton::Standard(Button::South);
        assert_eq!(keys.bind_for_pad(south), Some(Bind::Select));
        keys.set_pad(Bind::TechScreen, south);
        assert_eq!(keys.bind_for_pad(south), Some(Bind::TechScreen));
        assert_eq!(keys.pad_of(Bind::Select), None, "taken from the old job");
        keys.clear_pad(Bind::TechScreen);
        assert_eq!(keys.bind_for_pad(south), None);
    }

    #[test]
    fn a_file_from_before_controllers_keeps_the_usual_buttons() {
        let read = Settings::parse("key.pause = P, none\n");
        assert_eq!(read.keys.of(Bind::TogglePause), [Some(KeyCode::KeyP), None]);
        assert_eq!(
            read.keys.pad_of(Bind::TogglePause),
            Some(PadButton::Standard(Button::West)),
            "no third place in the file: the usual button stays"
        );
        let cleared = Settings::parse("key.pause = P, none, none\n");
        assert_eq!(cleared.keys.pad_of(Bind::TogglePause), None);
    }

    #[test]
    fn the_usual_pad_buttons_are_each_used_once_and_the_pad_can_play_the_game() {
        let keys = Keys::default();
        let mut used = Vec::new();
        for bind in Bind::ALL {
            if let Some(button) = keys.pad_of(bind) {
                assert!(!used.contains(&button), "{button:?} does two jobs");
                used.push(button);
            }
        }
        // What a player with only a pad needs: move, zoom, click, pause, change speed, open the menu.
        for bind in [
            Bind::PanLeft,
            Bind::PanRight,
            Bind::PanUp,
            Bind::PanDown,
            Bind::ZoomIn,
            Bind::ZoomOut,
            Bind::Select,
            Bind::TogglePause,
            Bind::Faster,
            Bind::Slower,
            Bind::OpenMenu,
        ] {
            assert!(keys.pad_of(bind).is_some(), "{bind:?} has no pad button");
        }
    }

    #[test]
    fn the_cap_spaces_frames_out() {
        let start = Instant::now();
        assert_eq!(next_frame_at(start, 0, start), None, "no cap, no wait");
        let due = next_frame_at(start, 50, start).expect("a frame was just drawn");
        assert_eq!(due - start, Duration::from_millis(20));
        assert_eq!(
            next_frame_at(start, 50, start + Duration::from_millis(25)),
            None
        );
    }
}
