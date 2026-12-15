//! Screens and their presentation.
//!
//! The UI never mutates the game directly. Each screen draws itself and returns
//! [`Action`]s describing what the player asked for, which [`crate::app`] then
//! carries out. That keeps state transitions in one place instead of scattered
//! through button handlers, and lets the screens be reasoned about on their own.

pub mod buildings;
pub mod commandbar;
pub mod console;
pub mod country;
pub mod demography;
pub mod hud;
pub mod menus;
pub mod nation_picker;
pub mod tech;
pub mod trade;
pub mod widgets;

use std::path::PathBuf;

use moc_core::{CountryTag, ScenarioId, Speed};
use moc_map::ProvinceId;

use crate::session::MapMode;

/// Something the player asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Move to a different screen.
    ShowMainMenu,
    ShowNewGame,
    ShowLoadGame,
    /// Begin a campaign.
    StartGame {
        scenario: ScenarioId,
        player: Option<CountryTag>,
        /// Set from the new game screen's options. `true` means the campaign
        /// runs past the scenario's own end date instead of stopping there.
        disable_end_date: bool,
        /// Set from the new game screen's options. `false` folds Somaliland,
        /// Kosovo and Palestine into the country that claims each of them.
        enable_disputed_countries: bool,
    },
    /// Take charge of a country in a campaign that has just opened.
    ChooseNation(CountryTag),
    /// Carry on without a country of one's own.
    Observe,
    /// Turn one of this game's settings on or off.
    SetSetting(moc_core::Setting, bool),
    LoadSave(PathBuf),
    DeleteSave(PathBuf),
    SaveGame(String),
    /// Leave the campaign and return to the main menu.
    AbandonGame,
    SetSpeed(Speed),
    TogglePause,
    SetMapMode(MapMode),
    /// Give the selected province a name for this campaign. An empty name
    /// restores the one the map gives it.
    RenameProvince(ProvinceId, String),
    /// Close the province sidebar.
    ClearSelection,
    /// Show or hide the technology screen.
    ToggleTechScreen,
    /// Run one line of debug console input.
    RunConsoleCommand(String),
    /// Put up buildings of one kind in the selected province's holding.
    Build(ProvinceId, moc_core::Building, u32),
    /// Point idle buildings of one kind at a product. The string is a good key.
    Specialise(ProvinceId, moc_core::Building, String, u32),
    /// Move buildings of one kind in a province from one group to another: the group they
    /// leave and the group they join (each is what it is set to and how it is worked; idle
    /// is a group too), and how many. Splitting a group, working a product two ways at
    /// once, merging groups and releasing buildings are all this.
    MoveBuildings(
        ProvinceId,
        moc_core::Building,
        crate::session::GroupRef,
        crate::session::GroupRef,
        u32,
    ),
    /// Pay toward the output of some of a group of buildings: how many, and the share of its value (zero buildings stops it).
    SetSubsidy(
        ProvinceId,
        moc_core::Building,
        crate::session::GroupRef,
        u32,
        f32,
    ),
    /// Show a tab of the province panel (the Building button opens its Buildings tab).
    ShowSidebarTab(hud::SidebarTab),
    /// Make a province the selection and bring it into view: what the lookup does.
    SelectProvince(ProvinceId),
    /// Start placing a substation in a province: the next click on a neighbouring
    /// province says which way its wire runs.
    PlaceSubstation(ProvinceId),
    /// Work the buildings of one kind in a province that are set to a good in a
    /// different way: building, good key, mode key.
    SetMode(ProvinceId, moc_core::Building, String, String),
    /// Put a standing trade order in for the player's country.
    AddTrade(
        moc_core::TradeDirection,
        moc_core::economy::GoodId,
        f32,
        moc_core::TradePartner,
    ),
    /// Change how much a trade order asks for a week; zero cancels it.
    SetTradeAmount(u32, f32),
    /// Ask a country for transit access: a share of its ports, a price a week, and whether the player's trade through
    /// them obeys its embargoes.
    TransitRequest(CountryTag, f32, i64, bool),
    /// Charge a tariff on a good (or every good) from a country (or everywhere): the share of the price on top.
    SetTariff(Option<moc_core::economy::GoodId>, Option<CountryTag>, f32),
    /// Take one of the player's tariffs off.
    LiftTariff(u32),
    /// Embargo a country: it sells nothing to it, buys nothing from it, or both.
    Embargo(CountryTag, bool, bool),
    /// Lift the player's own embargo on a country.
    LiftEmbargo(CountryTag),
    /// Work on a country's opinion of the player, or stop.
    Campaign(CountryTag, Option<moc_core::Campaign>),
    /// Offer a country money and a promise (in days) to have its embargo on the player lifted.
    ProposeRelease(CountryTag, i64, u32),
    /// Answer an offer about an embargo.
    ReleaseAnswer(u32, moc_core::ReleaseReply),
    /// Take back an offer about an embargo.
    ReleaseEnd(u32),
    /// Answer the terms of a transit agreement waiting on the player.
    TransitAnswer(u32, moc_core::TransitReply),
    /// End a transit agreement, or take back an offer.
    TransitEnd(u32),
    /// Give up placing a substation, or redirecting a line.
    CancelPlacing,
    /// Take out the line between a substation's province and a neighbour.
    RemoveLink(ProvinceId, ProvinceId),
    /// Start redirecting a line: the province it runs from and the one it ran to.
    RedirectLink(ProvinceId, ProvinceId),
    Quit,
}

/// The game's colour scheme: ink and parchment over a dark slate ground.
pub mod theme {
    use egui::Color32;

    pub const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
    pub const PANEL: Color32 = Color32::from_rgb(26, 31, 39);
    pub const PANEL_RAISED: Color32 = Color32::from_rgb(35, 42, 52);
    pub const BORDER: Color32 = Color32::from_rgb(58, 68, 82);
    pub const TEXT: Color32 = Color32::from_rgb(222, 216, 202);
    pub const TEXT_DIM: Color32 = Color32::from_rgb(146, 148, 152);
    pub const ACCENT: Color32 = Color32::from_rgb(198, 158, 88);
    pub const DANGER: Color32 = Color32::from_rgb(178, 82, 74);
    /// A warning short of danger: nearly full, or running short.
    pub const WARN: Color32 = Color32::from_rgb(214, 150, 70);
    /// Something going well.
    pub const GOOD: Color32 = Color32::from_rgb(112, 168, 120);
    /// A fact about the place rather than a state of play.
    pub const INFO: Color32 = Color32::from_rgb(110, 150, 204);

    /// Background the menu screens clear the frame to, matched to [`BACKGROUND`]
    /// so the GPU clear and the egui panel are the same colour.
    pub const MENU_CLEAR: moc_core::Color = moc_core::Color([18, 22, 28]);
}

/// Applies the game's visual style to an egui context. Call once at startup.
pub fn install_theme(ctx: &egui::Context) {
    // The game commits to a single dark look, so the theme is pinned rather
    // than following the desktop's light/dark preference, and it is applied to
    // both style slots so nothing can switch out from under it.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(apply_style);
}

fn apply_style(style: &mut egui::Style) {
    use egui::{FontFamily, FontId, TextStyle};

    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(30.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(17.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(13.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(15.0, FontFamily::Monospace),
        ),
    ]
    .into();

    let visuals = &mut style.visuals;
    visuals.dark_mode = true;
    visuals.panel_fill = theme::PANEL;
    visuals.window_fill = theme::PANEL;
    visuals.extreme_bg_color = theme::BACKGROUND;
    visuals.override_text_color = Some(theme::TEXT);
    visuals.window_stroke = egui::Stroke::new(1.0, theme::BORDER);
    visuals.window_corner_radius = egui::CornerRadius::same(6);
    visuals.selection.bg_fill = theme::ACCENT.gamma_multiply(0.45);
    visuals.selection.stroke = egui::Stroke::new(1.0, theme::TEXT);

    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(4);
    }
    visuals.widgets.noninteractive.bg_fill = theme::PANEL;
    visuals.widgets.inactive.bg_fill = theme::PANEL_RAISED;
    visuals.widgets.inactive.weak_bg_fill = theme::PANEL_RAISED;
    visuals.widgets.hovered.bg_fill = theme::BORDER;
    visuals.widgets.hovered.weak_bg_fill = theme::BORDER;
    visuals.widgets.active.bg_fill = theme::ACCENT.gamma_multiply(0.6);
    visuals.widgets.active.weak_bg_fill = theme::ACCENT.gamma_multiply(0.6);

    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
}

/// A full-width menu button, sized consistently across the menu screens.
pub fn menu_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [260.0, 44.0],
        egui::Button::new(egui::RichText::new(label).size(18.0)),
    )
}

/// A framed card used for grouping content on the menu screens.
pub fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::PANEL_RAISED)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::same(14))
        .show(ui, add_contents);
}

/// Formats a Unix timestamp as a readable date and time.
///
/// The save browser needs to show when each save was written, and this is the
/// only place the game touches wall-clock time — not worth a date/time
/// dependency when the calendar module already does the hard part.
pub fn format_timestamp(seconds_since_epoch: u64) -> String {
    let days = (seconds_since_epoch / 86_400) as i32;
    let seconds_today = seconds_since_epoch % 86_400;
    let date = moc_core::Date::from_days(days);
    format!(
        "{date} {:02}:{:02}",
        seconds_today / 3600,
        seconds_today % 3600 / 60
    )
}

/// Formats a day count as years and days of campaign time.
pub fn format_playtime(days: u64) -> String {
    match (days / 365, days % 365) {
        (0, 0) => "just started".to_owned(),
        (0, days) => format!("{days} days"),
        (1, 0) => "1 year".to_owned(),
        (years, 0) => format!("{years} years"),
        (1, days) => format!("1 year, {days} days"),
        (years, days) => format!("{years} years, {days} days"),
    }
}

/// Formats a population with thousands separators, or a dash when unknown.
pub fn format_population(population: u64) -> String {
    if population == 0 {
        return "—".to_owned();
    }
    let digits = population.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_render_as_date_and_time() {
        // 2016-01-01T00:00:00Z
        assert_eq!(format_timestamp(1_451_606_400), "2016-01-01 00:00");
        // The same day, 13:45.
        assert_eq!(
            format_timestamp(1_451_606_400 + 13 * 3600 + 45 * 60),
            "2016-01-01 13:45"
        );
        assert_eq!(format_timestamp(0), "1970-01-01 00:00");
    }

    #[test]
    fn playtime_reads_naturally_at_every_scale() {
        assert_eq!(format_playtime(0), "just started");
        assert_eq!(format_playtime(5), "5 days");
        assert_eq!(format_playtime(365), "1 year");
        assert_eq!(format_playtime(370), "1 year, 5 days");
        assert_eq!(format_playtime(730), "2 years");
        assert_eq!(format_playtime(1000), "2 years, 270 days");
    }

    #[test]
    fn populations_are_grouped_and_unknowns_are_dashed() {
        assert_eq!(format_population(0), "—");
        assert_eq!(format_population(1), "1");
        assert_eq!(format_population(999), "999");
        assert_eq!(format_population(1000), "1,000");
        assert_eq!(format_population(321_000_000), "321,000,000");
        assert_eq!(format_population(1_234_567_890), "1,234,567,890");
    }
}
