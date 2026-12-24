//! The look of the game: three themes, the fonts they share, and the colours every screen draws with.
//!
//! A [`Kind`] is a whole look, not just a palette: colours, the heading face, how round the corners are and how heavy the
//! shadows. The three are
//!
//! - **Brass & ink**: dark navy panels with brass trim and a serif for headings, the war-room look of the game's own
//!   century and a half;
//! - **Parchment**: cream paper, sepia ink and oxblood, laid out like a ledger, for the 1836 campaign;
//! - **Modern**: flat graphite with a blue accent and a sans-serif throughout, for dense economy screens, the 2016 campaign.
//!
//! Which one a game shows is the player's [`Choice`]: one of the three, or `Auto`, which picks by the campaign's period.
//! Screens never name a colour: they ask the theme (`theme::text()`, `theme::accent()` and so on) and so change with it.
#![allow(dead_code)] // the palette and faces are taken up screen by screen as the interface is rebuilt

use std::sync::atomic::{AtomicU8, Ordering};

use moc_core::tr;
use moc_render::colour_vision::{self, Vision};

use egui::{Color32, FontFamily, FontId};

/// One of the three looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BrassInk,
    Parchment,
    Modern,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::BrassInk, Kind::Parchment, Kind::Modern];

    pub fn key(self) -> &'static str {
        match self {
            Kind::BrassInk => "brass",
            Kind::Parchment => "parchment",
            Kind::Modern => "modern",
        }
    }

    pub fn name(self) -> String {
        match self {
            Kind::BrassInk => tr!("look.brass"),
            Kind::Parchment => tr!("look.parchment"),
            Kind::Modern => tr!("look.modern"),
        }
    }

    pub fn blurb(self) -> String {
        match self {
            Kind::BrassInk => tr!("look.brass_blurb"),
            Kind::Parchment => tr!("look.parchment_blurb"),
            Kind::Modern => tr!("look.modern_blurb"),
        }
    }

    fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.key() == key)
    }

    fn index(self) -> u8 {
        match self {
            Kind::BrassInk => 0,
            Kind::Parchment => 1,
            Kind::Modern => 2,
        }
    }

    fn from_index(index: u8) -> Kind {
        match index {
            1 => Kind::Parchment,
            2 => Kind::Modern,
            _ => Kind::BrassInk,
        }
    }

    /// Whether panels are dark.
    pub fn is_dark(self) -> bool {
        self != Kind::Parchment
    }

    /// Whether the headings are in the serif face.
    pub fn has_serif_headings(self) -> bool {
        self != Kind::Modern
    }
}

/// What the player asked for: a fixed look, or the one that suits the campaign's period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Auto,
    Fixed(Kind),
}

impl Choice {
    pub fn key(self) -> &'static str {
        match self {
            Choice::Auto => "auto",
            Choice::Fixed(kind) => kind.key(),
        }
    }

    pub fn name(self) -> String {
        match self {
            Choice::Auto => tr!("look.by_period"),
            Choice::Fixed(kind) => kind.name(),
        }
    }

    /// The look this choice comes to in a campaign of the given scenario, or in the menus if there is none.
    pub fn resolve(self, scenario: Option<moc_core::ScenarioId>) -> Kind {
        match self {
            Choice::Fixed(kind) => kind,
            Choice::Auto => match scenario {
                Some(moc_core::ScenarioId::GrandCampaign1836) => Kind::Parchment,
                Some(moc_core::ScenarioId::ModernDay2016) => Kind::Modern,
                None => Kind::BrassInk,
            },
        }
    }

    /// Reads a saved choice: `theme = auto|brass|parchment|modern`. Anything else is `Auto`.
    pub fn parse(text: &str) -> Choice {
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            if name.trim() == "theme" {
                let value = value.trim();
                return Kind::from_key(value).map_or(Choice::Auto, Choice::Fixed);
            }
        }
        Choice::Auto
    }

    pub fn to_text(self) -> String {
        format!("theme = {}\n", self.key()) // no-tr: file format or font name
    }
}

fn interface_file() -> Option<std::path::PathBuf> {
    moc_core::data_root().map(|root| root.join("interface.txt"))
}

/// How the map looks, apart from how the panels do: the player's own pick, or whatever goes with the look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapChoice {
    /// The map of whichever look the interface has.
    Auto,
    /// Slate sea and paper land.
    Classic,
    /// An old chart: a pale wash of sea round cream land, with sepia lines.
    Chart,
    /// A cool grey map on a deep ground.
    Graphite,
    /// The earth as it is, with the countries tinted over it.
    Realistic,
}

impl MapChoice {
    pub const ALL: [MapChoice; 5] = [
        MapChoice::Auto,
        MapChoice::Classic,
        MapChoice::Chart,
        MapChoice::Graphite,
        MapChoice::Realistic,
    ];

    pub fn key(self) -> &'static str {
        match self {
            MapChoice::Auto => "auto",
            MapChoice::Classic => "classic",
            MapChoice::Chart => "chart",
            MapChoice::Graphite => "graphite",
            MapChoice::Realistic => "realistic",
        }
    }

    pub fn name(self) -> String {
        match self {
            MapChoice::Auto => tr!("map.auto"),
            MapChoice::Classic => tr!("map.classic"),
            MapChoice::Chart => tr!("map.chart"),
            MapChoice::Graphite => tr!("map.graphite"),
            MapChoice::Realistic => tr!("map.realistic"),
        }
    }

    pub fn blurb(self) -> String {
        match self {
            MapChoice::Auto => tr!("map.auto_blurb"),
            MapChoice::Classic => tr!("map.classic_blurb"),
            MapChoice::Chart => tr!("map.chart_blurb"),
            MapChoice::Graphite => tr!("map.graphite_blurb"),
            MapChoice::Realistic => tr!("map.realistic_blurb"),
        }
    }

    fn from_key(key: &str) -> Option<MapChoice> {
        MapChoice::ALL
            .into_iter()
            .find(|choice| choice.key() == key)
    }
}

/// Everything about how the game looks that the player chooses, and that is kept from one game to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interface {
    pub theme: Choice,
    pub map: MapChoice,
    /// Whether the mountains are shaded over the land.
    pub terrain: bool,
    /// Whether colours are adapted for a kind of colour blindness, and which kind.
    pub colourblind: bool,
    pub vision: Vision,
}

impl Default for Interface {
    fn default() -> Self {
        Self {
            theme: Choice::Auto,
            map: MapChoice::Auto,
            terrain: true,
            colourblind: false,
            vision: Vision::Deuteranopia,
        }
    }
}

impl Interface {
    /// The kind of colour vision colours are adapted for: usual vision when colourblind mode is off.
    pub fn effective_vision(self) -> Vision {
        if self.colourblind {
            self.vision
        } else {
            Vision::Normal
        }
    }

    /// Reads what was saved: lines of `theme = …`, `map = …` and `terrain = on|off`. What is missing or
    /// unrecognised is left as it is by default.
    pub fn parse(text: &str) -> Interface {
        let mut interface = Interface {
            theme: Choice::parse(text),
            ..Interface::default()
        };
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match name.trim() {
                "map" => {
                    interface.map = MapChoice::from_key(value).unwrap_or(MapChoice::Auto);
                }
                "terrain" => interface.terrain = value != "off",
                "colourblind" => interface.colourblind = value == "on",
                "colour_vision" => {
                    if let Some(vision) = Vision::from_key(value).filter(|v| *v != Vision::Normal) {
                        interface.vision = vision;
                    }
                }
                _ => {}
            }
        }
        interface
    }

    pub fn to_text(self) -> String {
        format!(
            "{}map = {}\nterrain = {}\ncolourblind = {}\ncolour_vision = {}\n", // no-tr: file format or font name
            self.theme.to_text(),
            self.map.key(),
            if self.terrain { "on" } else { "off" },
            if self.colourblind { "on" } else { "off" },
            self.vision.key(),
        )
    }

    /// Reads what is saved in the player's data directory, if anything is.
    pub fn load() -> Interface {
        interface_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Interface::default, |text| Interface::parse(&text))
    }

    /// Saves it. A failure to is not worth interrupting the game for.
    pub fn save(self) {
        if let Some(path) = interface_file() {
            if let Some(directory) = path.parent() {
                let _ = std::fs::create_dir_all(directory);
            }
            let _ = std::fs::write(path, self.to_text());
        }
    }
}

/// The colours and shapes of a look.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub panel: Color32,
    pub panel_raised: Color32,
    pub panel_sunken: Color32,
    pub border: Color32,
    /// The trim: a brass or sepia line that frames the things that matter.
    pub border_strong: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    /// The accent when it is pointed at or lit.
    pub accent_hi: Color32,
    /// Writing on top of an accent fill.
    pub on_accent: Color32,
    pub danger: Color32,
    pub warn: Color32,
    pub good: Color32,
    pub info: Color32,
    /// How round corners are.
    pub rounding: u8,
    /// The strength of shadows, from 0 to 255.
    pub shadow: u8,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn palette_of(kind: Kind) -> Palette {
    match kind {
        Kind::BrassInk => Palette {
            background: rgb(13, 19, 26),
            panel: rgb(21, 29, 39),
            panel_raised: rgb(31, 41, 53),
            panel_sunken: rgb(15, 22, 30),
            border: rgb(47, 61, 76),
            border_strong: rgb(122, 106, 68),
            text: rgb(234, 227, 210),
            text_dim: rgb(154, 163, 173),
            accent: rgb(212, 169, 90),
            accent_hi: rgb(242, 203, 126),
            on_accent: rgb(26, 20, 8),
            danger: rgb(208, 100, 90),
            warn: rgb(227, 154, 71),
            good: rgb(130, 190, 140),
            info: rgb(116, 165, 221),
            rounding: 4,
            shadow: 150,
        },
        Kind::Parchment => Palette {
            background: rgb(244, 235, 214),
            panel: rgb(232, 220, 191),
            panel_raised: rgb(243, 233, 208),
            panel_sunken: rgb(220, 207, 173),
            border: rgb(176, 154, 108),
            border_strong: rgb(122, 92, 46),
            text: rgb(42, 32, 22),
            text_dim: rgb(107, 91, 69),
            accent: rgb(140, 47, 27),
            accent_hi: rgb(168, 69, 43),
            on_accent: rgb(246, 235, 210),
            danger: rgb(158, 43, 37),
            warn: rgb(178, 106, 28),
            good: rgb(63, 107, 58),
            info: rgb(47, 92, 138),
            rounding: 2,
            shadow: 70,
        },
        Kind::Modern => Palette {
            background: rgb(15, 18, 23),
            panel: rgb(23, 27, 34),
            panel_raised: rgb(31, 36, 45),
            panel_sunken: rgb(18, 21, 27),
            border: rgb(42, 49, 60),
            border_strong: rgb(59, 69, 84),
            text: rgb(231, 234, 240),
            text_dim: rgb(142, 152, 168),
            accent: rgb(79, 155, 255),
            accent_hi: rgb(125, 181, 255),
            on_accent: rgb(7, 16, 31),
            danger: rgb(240, 87, 95),
            warn: rgb(243, 163, 59),
            good: rgb(70, 194, 138),
            info: rgb(127, 156, 245),
            rounding: 7,
            shadow: 120,
        },
    }
}

static SELECTED: AtomicU8 = AtomicU8::new(0);
static APPLIED: AtomicU8 = AtomicU8::new(u8::MAX);

/// The look in use.
pub fn kind() -> Kind {
    Kind::from_index(SELECTED.load(Ordering::Relaxed))
}

/// Switches the look. It takes effect for the style at the next [`refresh`].
pub fn set_kind(kind: Kind) {
    SELECTED.store(kind.index(), Ordering::Relaxed);
}

pub fn palette() -> Palette {
    palette_for(kind(), colour_vision::current())
}

/// A colour as a person with the kind of colour vision in use is better shown it. Colours that come from the map
/// (a country's, a people's) pass through this so that the interface agrees with the map.
pub fn adapt(color: Color32) -> Color32 {
    adapt_for(colour_vision::current(), color)
}

fn adapt_for(vision: Vision, color: Color32) -> Color32 {
    if vision == Vision::Normal {
        return color;
    }
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let [r, g, b] = colour_vision::adapt_srgb8_for(vision, [r, g, b]);
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The palette of a look for a kind of colour vision. Every colour is adapted, and the four that say how things are
/// going (good, warning, danger, information) are chosen afresh from colours that stay apart for that vision: the
/// Okabe-Ito set for red-green, and another for blue-yellow.
pub fn palette_for(kind: Kind, vision: Vision) -> Palette {
    let mut palette = palette_of(kind);
    if vision == Vision::Normal {
        return palette;
    }
    let adapt = |color: Color32| adapt_for(vision, color);
    // With no colour at all the neutrals (panels, borders, writing) are grey to the person already, and turning
    // their faint tints into lightness would only cost them contrast: leave them.
    if vision != Vision::Achromatopsia {
        palette.background = adapt(palette.background);
        palette.panel = adapt(palette.panel);
        palette.panel_raised = adapt(palette.panel_raised);
        palette.panel_sunken = adapt(palette.panel_sunken);
        palette.border = adapt(palette.border);
        palette.border_strong = adapt(palette.border_strong);
        palette.text = adapt(palette.text);
        palette.text_dim = adapt(palette.text_dim);
        palette.on_accent = adapt(palette.on_accent);
    }
    palette.accent = adapt(palette.accent);
    palette.accent_hi = adapt(palette.accent_hi);
    let status = match vision {
        Vision::Protanopia | Vision::Deuteranopia => Some([
            rgb(0, 114, 178),
            rgb(240, 228, 66),
            rgb(213, 94, 0),
            rgb(86, 180, 233),
        ]),
        Vision::Tritanopia => Some([
            rgb(0, 158, 115),
            rgb(240, 160, 60),
            rgb(213, 40, 50),
            rgb(204, 121, 167),
        ]),
        // With no colour, the colours say nothing; the adapted ones are different greys.
        _ => None,
    };
    match status {
        Some([good, warn, danger, info]) => {
            palette.good = good;
            palette.warn = warn;
            palette.danger = danger;
            palette.info = info;
        }
        None => {
            palette.good = adapt(palette.good);
            palette.warn = adapt(palette.warn);
            palette.danger = adapt(palette.danger);
            palette.info = adapt(palette.info);
        }
    }
    palette
}

pub fn background() -> Color32 {
    palette().background
}
pub fn panel() -> Color32 {
    palette().panel
}
pub fn panel_raised() -> Color32 {
    palette().panel_raised
}
pub fn panel_sunken() -> Color32 {
    palette().panel_sunken
}
pub fn border() -> Color32 {
    palette().border
}
pub fn border_strong() -> Color32 {
    palette().border_strong
}
pub fn text() -> Color32 {
    palette().text
}
pub fn text_dim() -> Color32 {
    palette().text_dim
}
pub fn accent() -> Color32 {
    palette().accent
}
pub fn accent_hi() -> Color32 {
    palette().accent_hi
}
pub fn on_accent() -> Color32 {
    palette().on_accent
}
pub fn danger() -> Color32 {
    palette().danger
}
/// A warning short of danger: nearly full, or running short.
pub fn warn() -> Color32 {
    palette().warn
}
/// Something going well.
pub fn good() -> Color32 {
    palette().good
}
/// A fact about the place rather than a state of play.
pub fn info() -> Color32 {
    palette().info
}
pub fn rounding() -> u8 {
    palette().rounding
}

/// The colour a menu screen clears the frame to, matched to the panels so the GPU clear and the egui panel are one.
pub fn menu_clear() -> moc_core::Color {
    let background = match kind() {
        // The parchment look keeps a dark desk under the paper.
        Kind::Parchment => rgb(36, 28, 20),
        _ => palette().background,
    };
    moc_core::Color([background.r(), background.g(), background.b()])
}

/// The map's own colours: the sea, the neutral land and the borders, for the map the player chose, or for the look of
/// the interface if they chose to match it.
pub fn map_style(look: Kind, choice: MapChoice) -> moc_render::MapStyle {
    let mut style = moc_render::MapStyle::default();
    let choice = match choice {
        MapChoice::Auto => match look {
            Kind::BrassInk => MapChoice::Classic,
            Kind::Parchment => MapChoice::Chart,
            Kind::Modern => MapChoice::Graphite,
        },
        other => other,
    };
    match choice {
        MapChoice::Auto | MapChoice::Classic => {}
        MapChoice::Chart => {
            style.ocean = moc_core::Color([160, 180, 184]);
            style.deep = moc_core::Color([112, 140, 156]);
            style.land = moc_core::Color([234, 221, 188]);
            style.border = moc_core::Color([96, 62, 40]);
        }
        MapChoice::Graphite => {
            style.ocean = moc_core::Color([36, 54, 76]);
            style.deep = moc_core::Color([9, 15, 26]);
            style.land = moc_core::Color([176, 185, 198]);
            style.border = moc_core::Color([38, 46, 60]);
        }
        MapChoice::Realistic => {
            // The sea and the land are in the picture; what is laid over it is only a tint. The sea's colour here is
            // the picture's own, for the lakes and rivers laid over it.
            style.ocean = moc_core::Color([121, 170, 205]);
            style.deep = moc_core::Color([58, 100, 148]);
            style.land = moc_core::Color([210, 200, 170]);
            style.border = moc_core::Color([58, 48, 40]);
            style.neutral_opacity = 0.0;
            style.tint_opacity = 0.55;
        }
    }
    style
}

/// Lakes, rivers and canals for this map: all the colour of the sea by the shore, so that they run into it without a
/// seam. A salt lake is that colour gone half grey.
pub fn water_style(look: Kind, choice: MapChoice) -> moc_render::WaterStyle {
    let sea = map_style(look, choice).ocean;
    let salt = moc_core::Color(sea.0.map(|c| ((u16::from(c) + 140) / 2) as u8));
    moc_render::WaterStyle {
        fresh: sea,
        saline: salt,
        river: sea,
        ..Default::default()
    }
}

/// The map chosen, for what paints water over it (the canals).
static MAP: AtomicU8 = AtomicU8::new(0);

pub fn set_map_choice(choice: MapChoice) {
    let index = MapChoice::ALL
        .iter()
        .position(|&c| c == choice)
        .unwrap_or(0);
    MAP.store(index as u8, Ordering::Relaxed);
}

/// The colour of the water on the map in use.
pub fn map_water() -> Color32 {
    let choice = MapChoice::ALL[usize::from(MAP.load(Ordering::Relaxed)) % MapChoice::ALL.len()];
    let [r, g, b] = map_style(kind(), choice).ocean.0;
    adapt(Color32::from_rgb(r, g, b))
}

/// What of the relief is drawn for these choices.
pub fn relief_style(look: Kind, choice: MapChoice, terrain: bool) -> moc_render::ReliefStyle {
    let map = map_style(look, choice);
    moc_render::ReliefStyle {
        terrain,
        strength: if choice == MapChoice::Realistic {
            0.55
        } else {
            1.0
        },
        realistic: choice == MapChoice::Realistic,
        sea: map.ocean,
        deep: map.deep,
    }
}

// ---- Fonts ---------------------------------------------------------------------------------------------------------

const INTER_REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.otf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../../assets/fonts/Inter-SemiBold.otf");
const CALADEA_REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/Caladea-Regular.ttf");
const CALADEA_BOLD: &[u8] = include_bytes!("../../../../assets/fonts/Caladea-Bold.ttf");
// Noto Sans and Noto Serif stand behind Inter and Caladea: they have the rarer Latin letters (Vietnamese, Icelandic,
// Maltese, the African alphabets...) the first two lack, and the signs between the scripts.
const NOTO_SANS: &[u8] = include_bytes!("../../../../assets/fonts/NotoSans-Regular.ttf");
const NOTO_SERIF: &[u8] = include_bytes!("../../../../assets/fonts/NotoSerif-Regular.ttf");
const NOTO_SERIF_BOLD: &[u8] = include_bytes!("../../../../assets/fonts/NotoSerif-Bold.ttf");

/// The fonts of the scripts the chosen language is written in, read from `assets/fonts/scripts/` (see `ui::fonts`).
static SCRIPT_FONTS: std::sync::Mutex<Vec<(String, std::sync::Arc<egui::FontData>)>> =
    std::sync::Mutex::new(Vec::new());

/// The face headings and titles are set in: a serif in two of the looks, a heavy sans in the third.
pub fn display_family() -> FontFamily {
    if kind().has_serif_headings() {
        FontFamily::Name("display".into())
    } else {
        FontFamily::Name("strong".into())
    }
}

/// A heading: titles of panels and screens.
pub fn display(size: f32) -> FontId {
    FontId::new(size, display_family())
}

/// The semibold interface face: labels that need to stand out from their neighbours.
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

/// The serif regular face, for quotations and descriptions that read as prose.
pub fn prose(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("prose".into()))
}

fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("Inter", INTER_REGULAR),             // no-tr: file format or font name
        ("Inter-SemiBold", INTER_SEMIBOLD),   // no-tr: file format or font name
        ("Caladea", CALADEA_REGULAR),         // no-tr: file format or font name
        ("Caladea-Bold", CALADEA_BOLD),       // no-tr: file format or font name
        ("Noto Sans", NOTO_SANS),             // no-tr: file format or font name
        ("Noto Serif", NOTO_SERIF),           // no-tr: file format or font name
        ("Noto Serif Bold", NOTO_SERIF_BOLD), // no-tr: file format or font name
    ] {
        fonts.font_data.insert(
            name.to_owned(),
            std::sync::Arc::new(egui::FontData::from_static(bytes)),
        );
    }
    // The scripts of the chosen language come after the faces above and before egui's own fonts (symbols, emoji).
    let scripts: Vec<String> = SCRIPT_FONTS
        .lock()
        .map(|list| {
            list.iter()
                .map(|(name, data)| {
                    fonts.font_data.insert(name.clone(), data.clone());
                    name.clone()
                })
                .collect()
        })
        .unwrap_or_default();
    // What a face has no glyph for falls through to egui's own fonts.
    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with = |first: &str, behind: &str| {
        let mut list = vec![first.to_owned(), behind.to_owned()];
        list.extend(scripts.iter().cloned());
        list.extend(fallback.iter().cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with("Inter", "Noto Sans"));
    fonts.families.insert(
        FontFamily::Name("strong".into()),
        with("Inter-SemiBold", "Noto Sans"),
    );
    fonts.families.insert(
        FontFamily::Name("display".into()),
        with("Caladea-Bold", "Noto Serif Bold"),
    );
    fonts.families.insert(
        FontFamily::Name("prose".into()),
        with("Caladea", "Noto Serif"),
    );
    fonts
}

/// Sets the fonts of the scripts the language in use is written in (`(name, bytes)` from `ui::fonts::read`) and installs
/// them. An empty list goes back to the built-in faces only.
pub fn set_script_fonts(ctx: &egui::Context, fonts: Vec<(String, Vec<u8>)>) {
    if let Ok(mut list) = SCRIPT_FONTS.lock() {
        *list = fonts
            .into_iter()
            .map(|(name, bytes)| (name, std::sync::Arc::new(egui::FontData::from_owned(bytes))))
            .collect();
    }
    ctx.set_fonts(font_definitions());
}

// ---- Applying a look -----------------------------------------------------------------------------------------------

/// Installs the fonts and the current look. Call once at startup.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
    apply(ctx);
}

/// Re-applies the look if it has changed since it was last applied. Cheap to call every frame.
pub fn refresh(ctx: &egui::Context) {
    if APPLIED.load(Ordering::Relaxed) != signature() {
        apply(ctx);
    }
}

/// The look and the colour vision in use, as one number, to tell when either has changed.
fn signature() -> u8 {
    SELECTED.load(Ordering::Relaxed) + 8 * colour_vision::current().index()
}

fn apply(ctx: &egui::Context) {
    let kind = kind();
    let palette = palette();
    ctx.set_theme(if kind.is_dark() {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.all_styles_mut(|style| apply_style(style, kind, &palette));
    APPLIED.store(signature(), Ordering::Relaxed);
}

fn apply_style(style: &mut egui::Style, kind: Kind, palette: &Palette) {
    use egui::TextStyle;

    style.text_styles = [
        (TextStyle::Heading, display(27.0)),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Button, strong(15.0)),
        (
            TextStyle::Small,
            FontId::new(12.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(14.0, FontFamily::Monospace),
        ),
    ]
    .into();

    let round = egui::CornerRadius::same(palette.rounding);
    let mut visuals = if kind.is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = kind.is_dark();
    visuals.override_text_color = None;
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.panel;
    visuals.extreme_bg_color = palette.panel_sunken;
    visuals.faint_bg_color = palette.panel_raised;
    visuals.code_bg_color = palette.panel_sunken;
    visuals.window_stroke = egui::Stroke::new(1.0, palette.border_strong);
    visuals.window_corner_radius = egui::CornerRadius::same(palette.rounding + 2);
    visuals.menu_corner_radius = round;
    visuals.hyperlink_color = palette.accent_hi;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.danger;
    visuals.selection.bg_fill = palette.accent.gamma_multiply(0.38);
    visuals.selection.stroke = egui::Stroke::new(1.0, palette.accent_hi);
    let shadow = |blur: u8, offset: i8| egui::Shadow {
        offset: [0, offset],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(palette.shadow),
    };
    visuals.window_shadow = shadow(24, 8);
    visuals.popup_shadow = shadow(14, 4);

    let w = &mut visuals.widgets;
    w.noninteractive.bg_fill = palette.panel;
    w.noninteractive.weak_bg_fill = palette.panel;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0, palette.border);
    w.noninteractive.fg_stroke = egui::Stroke::new(1.0, palette.text);
    w.noninteractive.corner_radius = round;

    w.inactive.bg_fill = palette.panel_raised;
    w.inactive.weak_bg_fill = palette.panel_raised;
    w.inactive.bg_stroke = egui::Stroke::new(1.0, palette.border);
    w.inactive.fg_stroke = egui::Stroke::new(1.0, palette.text);
    w.inactive.corner_radius = round;

    let lit = palette.panel_raised.lerp_to_gamma(palette.accent, 0.20);
    w.hovered.bg_fill = lit;
    w.hovered.weak_bg_fill = lit;
    w.hovered.bg_stroke = egui::Stroke::new(1.0, palette.accent);
    w.hovered.fg_stroke = egui::Stroke::new(1.5, palette.text);
    w.hovered.corner_radius = round;
    w.hovered.expansion = 0.0;

    // While pressed. The text stays the ordinary colour: egui takes "strong" text from this state, so a text
    // colour made for sitting on a solid accent would turn every strong label pale on a light look.
    let pressed = palette.panel_raised.lerp_to_gamma(palette.accent, 0.45);
    w.active.bg_fill = pressed;
    w.active.weak_bg_fill = pressed;
    w.active.bg_stroke = egui::Stroke::new(1.0, palette.accent_hi);
    w.active.fg_stroke = egui::Stroke::new(1.5, palette.text);
    w.active.corner_radius = round;
    w.active.expansion = 0.0;

    w.open.bg_fill = lit;
    w.open.weak_bg_fill = lit;
    w.open.bg_stroke = egui::Stroke::new(1.0, palette.accent);
    w.open.fg_stroke = egui::Stroke::new(1.0, palette.text);
    w.open.corner_radius = round;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.scroll = egui::style::ScrollStyle::floating();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lakes_and_rivers_are_the_colour_of_the_sea_on_every_map() {
        let light = |c: moc_core::Color| c.0.iter().map(|&v| u32::from(v)).sum::<u32>();
        for look in [Kind::BrassInk, Kind::Parchment, Kind::Modern] {
            for choice in MapChoice::ALL {
                let map = map_style(look, choice);
                let water = water_style(look, choice);
                assert_eq!(water.fresh, map.ocean, "{look:?} {choice:?}");
                assert_eq!(water.river, map.ocean, "{look:?} {choice:?}");
                assert!(light(map.deep) < light(map.ocean), "{look:?} {choice:?}");
                let relief = relief_style(look, choice, true);
                assert_eq!((relief.sea, relief.deep), (map.ocean, map.deep));
            }
        }
    }

    #[test]
    fn the_choice_is_read_and_written_as_one_line() {
        assert_eq!(
            Choice::parse("theme = parchment\n"),
            Choice::Fixed(Kind::Parchment)
        );
        assert_eq!(
            Choice::parse("# a comment\ntheme=modern"),
            Choice::Fixed(Kind::Modern)
        );
        assert_eq!(Choice::parse("theme = auto"), Choice::Auto);
        // Nothing, or nonsense, is the default.
        assert_eq!(Choice::parse(""), Choice::Auto);
        assert_eq!(Choice::parse("theme = neon"), Choice::Auto);
        for choice in [
            Choice::Auto,
            Choice::Fixed(Kind::BrassInk),
            Choice::Fixed(Kind::Parchment),
            Choice::Fixed(Kind::Modern),
        ] {
            assert_eq!(Choice::parse(&choice.to_text()), choice);
        }
    }

    #[test]
    fn by_period_picks_parchment_for_1836_and_modern_for_2016() {
        use moc_core::ScenarioId;
        assert_eq!(
            Choice::Auto.resolve(Some(ScenarioId::GrandCampaign1836)),
            Kind::Parchment
        );
        assert_eq!(
            Choice::Auto.resolve(Some(ScenarioId::ModernDay2016)),
            Kind::Modern
        );
        assert_eq!(Choice::Auto.resolve(None), Kind::BrassInk);
        // A fixed look is the same in any period.
        assert_eq!(
            Choice::Fixed(Kind::BrassInk).resolve(Some(ScenarioId::ModernDay2016)),
            Kind::BrassInk
        );
    }

    #[test]
    fn every_look_has_readable_text_on_its_panels() {
        // Contrast in the WCAG sense: text on panel at least 7:1, dim text at least 3.5:1, writing on the accent 4.5:1.
        fn luminance(color: Color32) -> f32 {
            let channel = |value: u8| {
                let v = f32::from(value) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
        }
        fn contrast(a: Color32, b: Color32) -> f32 {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        }
        for kind in Kind::ALL {
            let p = palette_of(kind);
            assert!(contrast(p.text, p.panel) >= 7.0, "{}: text", kind.name());
            assert!(
                contrast(p.text, p.panel_raised) >= 7.0,
                "{}: text on raised",
                kind.name()
            );
            assert!(
                contrast(p.text_dim, p.panel) >= 3.5,
                "{}: dim text",
                kind.name()
            );
            assert!(
                contrast(p.on_accent, p.accent) >= 4.5,
                "{}: on accent",
                kind.name()
            );
            for (name, colour) in [("danger", p.danger), ("good", p.good), ("accent", p.accent)] {
                assert!(
                    contrast(colour, p.panel) >= 3.0,
                    "{}: {name} on panel",
                    kind.name()
                );
            }
        }
    }

    #[test]
    fn the_interface_is_read_and_written_whole() {
        let saved = Interface {
            theme: Choice::Fixed(Kind::Parchment),
            map: MapChoice::Realistic,
            terrain: false,
            colourblind: true,
            vision: Vision::Tritanopia,
        };
        assert_eq!(Interface::parse(&saved.to_text()), saved);
        assert_eq!(saved.effective_vision(), Vision::Tritanopia);
        assert_eq!(Interface::default().effective_vision(), Vision::Normal);
        // An old file with only the look still reads, and the rest is as by default.
        assert_eq!(
            Interface::parse("theme = modern\n"),
            Interface {
                theme: Choice::Fixed(Kind::Modern),
                ..Interface::default()
            }
        );
        assert_eq!(Interface::parse("map = nonsense\n").map, MapChoice::Auto);
    }

    #[test]
    fn colourblind_mode_changes_every_look_and_keeps_the_status_colours_apart() {
        for kind in Kind::ALL {
            let usual = palette_for(kind, Vision::Normal);
            assert_eq!(
                usual.good,
                palette_of(kind).good,
                "usual vision changes nothing"
            );
            for vision in Vision::ALL {
                let adapted = palette_for(kind, vision);
                // Text must stay readable on the panel: its lightness against the panel's is kept.
                let light = |c: Color32| {
                    0.2126 * f32::from(c.r())
                        + 0.7152 * f32::from(c.g())
                        + 0.0722 * f32::from(c.b())
                };
                let before = (light(usual.text) - light(usual.panel)).abs();
                let after = (light(adapted.text) - light(adapted.panel)).abs();
                assert!(
                    after > before * 0.7,
                    "{kind:?}/{vision:?}: text lost its contrast"
                );
                // Good, warning and danger are three different colours.
                let status = [adapted.good, adapted.warn, adapted.danger];
                for (i, a) in status.iter().enumerate() {
                    for b in &status[i + 1..] {
                        assert_ne!(a, b, "{kind:?}/{vision:?}: two status colours are the same");
                    }
                }
            }
        }
        // For red-green blindness, good and danger look different to the person: they are blue and orange-red, not
        // green and red.
        for vision in [Vision::Protanopia, Vision::Deuteranopia] {
            let palette = palette_for(Kind::Modern, vision);
            let seen = |c: Color32| {
                colour_vision::simulate_linear(
                    vision,
                    [c.r(), c.g(), c.b()].map(|v| (f32::from(v) / 255.0).powf(2.2)),
                )
            };
            let (good, danger) = (seen(palette.good), seen(palette.danger));
            let apart = (good[0] - danger[0]).abs()
                + (good[1] - danger[1]).abs()
                + (good[2] - danger[2]).abs();
            assert!(
                apart > 0.25,
                "{vision:?}: good and danger look alike ({apart})"
            );
        }
    }

    #[test]
    fn colourblind_mode_is_read_from_an_old_file_as_off() {
        let read = Interface::parse("theme = parchment\n");
        assert!(!read.colourblind);
        let on = Interface::parse("colourblind = on\ncolour_vision = protanopia\n");
        assert_eq!(on.effective_vision(), Vision::Protanopia);
        // "normal" is not a kind to choose: it would turn the mode on and do nothing.
        let odd = Interface::parse("colourblind = on\ncolour_vision = normal\n");
        assert_eq!(odd.vision, Interface::default().vision);
    }

    #[test]
    fn the_kinds_round_trip_through_their_index_and_key() {
        for kind in Kind::ALL {
            assert_eq!(Kind::from_index(kind.index()), kind);
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
        }
    }
}
