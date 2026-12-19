//! What the player can change about how the game runs: its graphics, its keys and a few ways it behaves.
//!
//! These are kept in `settings.txt` in the data directory, a `name = value` to a line, and read again at the next
//! start. Anything missing or unreadable stays as by default, so a file from an older version, or one that was edited
//! by hand and edited wrongly, never stops the game from opening. The look of the interface is kept apart in
//! `interface.txt` and the volumes in `audio.txt`; this is the rest.

use winit::keyboard::KeyCode;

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
}

impl Bind {
    pub const ALL: [Bind; 14] = [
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
    ];

    /// What it is called on the settings screen.
    pub fn label(self) -> &'static str {
        match self {
            Bind::PanLeft => "Move the map left",
            Bind::PanRight => "Move the map right",
            Bind::PanUp => "Move the map up",
            Bind::PanDown => "Move the map down",
            Bind::TogglePause => "Pause or resume",
            Bind::Faster => "Faster",
            Bind::Slower => "Slower",
            Bind::Speed1 => "Speed 1",
            Bind::Speed2 => "Speed 2",
            Bind::Speed3 => "Speed 3",
            Bind::Speed4 => "Speed 4",
            Bind::Speed5 => "Speed 5",
            Bind::FitWorld => "Show the whole world",
            Bind::TechScreen => "Technology",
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
        }
    }
}

/// Which keys do what: two to each bind, so that the arrows and the letters can both move the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Keys {
    slots: [[Option<KeyCode>; 2]; Bind::ALL.len()],
}

impl Default for Keys {
    fn default() -> Self {
        let mut slots = [[None; 2]; Bind::ALL.len()];
        for bind in Bind::ALL {
            slots[bind.index()] = bind.defaults();
        }
        Self { slots }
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

/// The key a name stands for.
pub fn key_from_name(name: &str) -> Option<KeyCode> {
    KEY_NAMES
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(name))
        .map(|(key, _)| *key)
}

/// Everything in the settings file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub graphics: Graphics,
    pub behaviour: Behaviour,
    pub keys: Keys,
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
                    if let Some(bind) = other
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
             pause_when_unfocused = {}\npan_speed = {:.2}\nzoom_speed = {:.2}\n",
            self.graphics.max_fps,
            on(self.graphics.vsync),
            on(self.graphics.fullscreen),
            self.graphics.ui_scale,
            on(self.behaviour.pause_when_unfocused),
            self.behaviour.pan_speed,
            self.behaviour.zoom_speed,
        );
        match self.behaviour.adult {
            Some(true) => text.push_str("adult = yes\n"),
            Some(false) => text.push_str("adult = no\n"),
            None => {}
        }
        for bind in Bind::ALL {
            let names: Vec<&str> = self
                .keys
                .of(bind)
                .iter()
                .map(|key| key.and_then(key_name).unwrap_or("none"))
                .collect();
            text.push_str(&format!("key.{} = {}\n", bind.name(), names.join(", ")));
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
        };
        settings.keys.set(Bind::TogglePause, 0, KeyCode::KeyP);
        settings.keys.clear(Bind::PanLeft, 1);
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
