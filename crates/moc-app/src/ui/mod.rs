//! Screens and their presentation.
//!
//! The UI never mutates the game directly. Each screen draws itself and returns
//! [`Action`]s describing what the player asked for, which [`crate::app`] then
//! carries out. That keeps state transitions in one place instead of scattered
//! through button handlers, and lets the screens be reasoned about on their own.

pub mod buildings;
pub mod canal_art;
pub mod canal_dig;
pub mod canals;
pub mod commandbar;
pub mod console;
pub mod country;
pub mod demography;
pub mod economy;
pub mod exchanges;
pub mod fonts;
pub mod gallery;
pub mod hud;
pub mod icons;
pub mod kit;
pub mod menus;
pub mod nation_picker;
pub mod paintings;
pub mod settings;
pub mod tech;
pub mod theme;
pub mod trade;
pub mod widgets;

use std::path::PathBuf;

use moc_core::{CountryTag, ScenarioId, Speed, tr, tr_plural};
use moc_map::ProvinceId;

use crate::session::MapMode;

/// Something the player asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Set what the player's government takes of state buildings' profit, and its company tax.
    SetTaxPolicy(moc_core::tax::Policy),
    /// Opens the Market panel where the government's taxes and construction are set.
    OpenBudget,
    /// How much of the country's construction labour companies may use.
    SetCompanyBuilding(moc_core::construction::Allotment),
    /// The same for one state, or back to the country's setting with none.
    SetStateCompanyBuilding(u16, Option<moc_core::construction::Allotment>),
    /// Offers a company a price each for some of its buildings here.
    OfferForBuildings {
        province: moc_map::ProvinceId,
        building: moc_core::Building,
        good: Option<moc_core::GoodId>,
        company: moc_core::CompanyId,
        count: u32,
        /// What is offered for each.
        price: i64,
    },
    /// Puts some of the state's buildings here up for sale to companies, or takes them back with none.
    OfferBuildingsForSale {
        province: moc_map::ProvinceId,
        building: moc_core::Building,
        good: Option<moc_core::GoodId>,
        count: u32,
    },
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
    /// Open or close the settings window.
    ToggleSettings,
    /// Show another tab of it.
    SetSettingsTab(usize),
    /// Change how the game is drawn.
    SetGraphics(crate::settings::Graphics),
    /// Show the game in another language (its code).
    SetLanguage(String),
    /// Change how the game behaves.
    SetBehaviour(crate::settings::Behaviour),
    /// Wait for a key to give one place of a bind.
    Rebind(crate::settings::Bind, usize),
    /// Take the key from one place of a bind.
    ClearBind(crate::settings::Bind, usize),
    /// Wait for a controller button to give a bind.
    RebindPad(crate::settings::Bind),
    /// Take the controller button from a bind.
    ClearPad(crate::settings::Bind),
    /// Wait for an axis to be moved, to be the one of this job (0 to 3, as in `PadSettings::axes`).
    RebindAxis(usize),
    /// Change how controllers are read.
    SetPad(crate::settings::PadSettings),
    /// Put every key back as it was.
    ResetKeys,
    /// Set the volumes, and remember them.
    SetVolumes(crate::audio::Volumes),
    /// Go on to the next track of the music.
    SkipTrack,
    /// Pick the look of the game, and remember it.
    SetInterface(theme::Choice),
    /// Pick the look of the map, which is kept apart from the look of the interface.
    SetMapChoice(theme::MapChoice),
    /// Show the mountains shaded on the map, or not.
    SetTerrain(bool),
    /// Adapt colours for a kind of colour blindness, or stop.
    SetColourblind(bool),
    /// Pick the kind of colour blindness colours are adapted for.
    SetVision(moc_render::colour_vision::Vision),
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
    /// Put up buildings of one building subtype. The string is a good key.
    BuildSubtype(ProvinceId, moc_core::Building, String, u32),
    /// Switch buildings of one group in a province to another building subtype (idle ones are a
    /// group too), and how many. It takes construction.
    SwitchSubtype(
        ProvinceId,
        moc_core::Building,
        crate::session::GroupRef,
        crate::session::SwitchTo,
        u32,
    ),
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
    /// Start laying a pipeline of one building subtype (its good's key) from a province: the next click on another
    /// province says where it goes.
    LayPipeline(ProvinceId, String),
    /// Take a pipeline up, by its place among the lines.
    RemovePipeline(usize),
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
    /// Ban a good coming in or going out, with everybody or with one country.
    SetBan {
        direction: moc_core::trade::Direction,
        good: moc_core::economy::GoodId,
        partner: Option<CountryTag>,
    },
    /// Take one of the player's bans off.
    LiftBan(u32),
    /// Set a toll on a canal the player holds; `toll: None` takes an exception away.
    SetCanalToll {
        canal: String,
        country: Option<CountryTag>,
        good: Option<moc_core::economy::GoodId>,
        toll: Option<moc_core::shipping::Toll>,
    },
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
    /// Give up placing a substation, a pipeline or a canal, or redirecting a line.
    CancelPlacing,
    /// Start picking where a new stock exchange goes: the next click on the map places it.
    PlaceExchange,
    /// Buy (or, when not, sell) so many hundredths of a listed company's shares for the government.
    TradeShares(moc_core::CompanyId, u32, bool),
    /// Start picking a canal's way from a province: clicks and drags on the map take it on.
    DigCanalFrom(ProvinceId),
    /// Take the last province off the canal's way being picked.
    ShortenCanal,
    /// Pay for the canal picked on the map and start digging it.
    StartDigging,
    /// Stop digging a canal, by its number. What was paid is lost.
    GiveUpCanal(u32),
    /// Take out the line between a substation's province and a neighbour.
    RemoveLink(ProvinceId, ProvinceId),
    /// Start redirecting a line: the province it runs from and the one it ran to.
    RedirectLink(ProvinceId, ProvinceId),
    Quit,
}

/// The game's colour scheme: ink and parchment over a dark slate ground.
/// A full-width menu button, sized consistently across the menu screens.
pub fn menu_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [260.0, 44.0],
        egui::Button::new(egui::RichText::new(label).font(theme::strong(18.0))),
    )
}

/// A framed card used for grouping content on the menu screens.
pub fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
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
        "{date} {:02}:{:02}", // no-tr: ISO date and time in the save list
        seconds_today / 3600,
        seconds_today % 3600 / 60
    )
}

/// Formats a day count as years and days of campaign time.
pub fn format_playtime(days: u64) -> String {
    match (days / 365, days % 365) {
        (0, 0) => tr!("time.just_started"),
        (0, days) => tr_plural!("time.days", days),
        (years, 0) => tr_plural!("time.years", years),
        (years, days) => tr!(
            "time.years_and_days",
            years = tr_plural!("time.years", years),
            days = tr_plural!("time.days", days)
        ),
    }
}

/// Formats a population with thousands separators, or a dash when unknown.
pub fn format_population(population: u64) -> String {
    if population == 0 {
        return "—".to_owned();
    }
    moc_core::i18n::count(population)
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
