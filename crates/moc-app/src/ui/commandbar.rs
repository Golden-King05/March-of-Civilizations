//! The command bar along the bottom of the screen.
//!
//! Five controls: four square panels and a round one in the middle, which
//! stands proud of the row and is deliberately the largest of them, because map
//! modes are what a player reaches for most.
//!
//! ```text
//!     [ Population ] [ Budget ]  ( ◯ )  [ Production ] [ Building ]
//!                              map modes
//! ```
//!
//! The row itself floats over the map rather than sitting in a bar of its own,
//! so there is no permanent strip across the bottom and the map runs to the
//! edge of the window behind it.
//!
//! What opens *is* a real panel, though, and deliberately so. A floating area
//! is laid out unbounded in egui, which makes it claim a rectangle far larger
//! than it draws — large enough to swallow clicks meant for the map on the
//! other side of the screen. A panel reports an honest rect, so the map stays
//! clickable everywhere the panel is not. The floating row is simply lifted
//! clear of whichever panel is showing.
//!
//! There is a second, smaller row down the **left** edge, for the things that
//! are about the country rather than about the map: Market is the first of
//! them. It is a column rather than more buttons on the bottom row because the
//! bottom row is already the width of the circle plus four, and because these
//! belong to a different question — what do I *have*, rather than what am I
//! looking at.
//!
//! Map modes are the exception: a short column above the circle, since the
//! choice is one click and belongs next to the control that opened it. Building
//! takes the full width, because it is a working panel rather than a menu — it
//! has to show every kind of building, what room is left, and eventually what
//! each one costs.

use moc_core::Building;

use super::{Action, theme};
use crate::session::{GameSession, GroupRef, MapMode};

/// How far the row of controls floats above the bottom of the screen.
const BAR_MARGIN: f32 = 10.0;
/// Diameter of the map-mode button. Larger than the bar is tall, which is what
/// makes it sit proud of it.
const CIRCLE_DIAMETER: f32 = 76.0;
const BUTTON_WIDTH: f32 = 132.0;
/// Heights of the panels that open along the bottom. The floating row is
/// lifted clear of whichever is showing.
const BUILDING_PANEL_HEIGHT: f32 = 330.0;
const PLACEHOLDER_PANEL_HEIGHT: f32 = 120.0;
const MARKET_PANEL_WIDTH: f32 = 460.0;
const BUTTON_HEIGHT: f32 = 38.0;
/// The column down the left edge, and how far it clears the top bar.
const SIDE_BUTTON_WIDTH: f32 = 104.0;
const SIDE_MARGIN: f32 = 10.0;

/// Which panel the bar currently has open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    MapModes,
    Population,
    Budget,
    Production,
    Building,
    /// What the country produces. Opens down the left rather than along the
    /// bottom, because it is a list and a list wants height.
    Market,
}

/// The bar's own state: nothing but what it has open.
#[derive(Debug, Clone, Default)]
pub struct CommandBar {
    pub open: Panel,
    /// Which building card has its specialisation list open, if any. One at a
    /// time: the panel is a row of cards and two open lists would not fit.
    expanded: Option<Building>,
    /// Which building card has its ways of working open, if any.
    modes_open: Option<Building>,
    /// Which building card has its groups open, if any.
    groups_open: Option<Building>,
    /// A split being set up: some of a group moving to another thing.
    split: Option<SplitDraft>,
}

/// Part of a group of buildings on its way to being set to something else, or worked another
/// way: how many, and where they go.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SplitDraft {
    building: Building,
    /// The group they come out of.
    from: GroupRef,
    /// How many.
    count: u32,
    /// The good key of what they go to, or `None` for idle.
    to: Option<String>,
    /// The ways of working they go to, as mode keys. The plain way of a choice is not here.
    ways: Vec<String>,
}

impl SplitDraft {
    /// The group the buildings would join as things stand.
    fn target(&self) -> GroupRef {
        GroupRef {
            good: self.to.clone(),
            modes: if self.to.is_some() {
                moc_core::industry::normalize_modes(&self.ways.join(","))
            } else {
                String::new()
            },
        }
    }
}

impl CommandBar {
    /// How far above the bottom of the screen the row of controls sits, which
    /// is what anything opening out of it has to clear.
    fn lift(&self) -> f32 {
        CIRCLE_DIAMETER
            + BAR_MARGIN * 2.0
            + match self.open {
                Panel::Building => BUILDING_PANEL_HEIGHT,
                Panel::Population | Panel::Budget | Panel::Production => PLACEHOLDER_PANEL_HEIGHT,
                Panel::MapModes | Panel::None | Panel::Market => 0.0,
            }
    }

    /// Opens a panel, or closes it if it was already open.
    fn toggle(&mut self, panel: Panel) {
        self.open = if self.open == panel {
            Panel::None
        } else {
            panel
        };
    }

    pub fn close(&mut self) {
        self.open = Panel::None;
    }
}

/// Draws the bar and whatever it has open.
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    // The opened panel is added first so it takes the very bottom of the
    // screen; the row is added after and so sits above it.
    // The left panel is added before the bottom ones so it takes the full
    // height of the window and they sit across its foot, rather than the other
    // way round — a market list wants every pixel of height it can get.
    if bar.open == Panel::Market {
        market_panel(ui, session, bar);
    }
    match bar.open {
        Panel::Building => building_panel(ui, session, bar, actions),
        // Map modes open above the circle rather than stacking below.
        Panel::MapModes | Panel::None | Panel::Market => {}
        other => placeholder_panel(ui, bar, other),
    }

    side_column(ui, bar);
    bar_row(ui, session, bar);
    if bar.open == Panel::MapModes {
        map_mode_panel(ui, session, bar, actions);
    }
    schooling_legend(ui, session, bar);
}

/// The key to the schooling maps: the shade from the fewest to the most, and the shares they
/// stand for. Down in the right-hand corner, clear of the map mode list and the circle.
fn schooling_legend(ui: &mut egui::Ui, session: &GameSession, bar: &CommandBar) {
    let Some((level, low, high)) = session.schooling_legend() else {
        return;
    };
    egui::Area::new(egui::Id::new("schooling legend"))
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            egui::vec2(-14.0, -(bar.lift() + 14.0)),
        )
        .movable(false)
        .interactable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{}: share of people", level.name()))
                            .size(13.0)
                            .color(theme::TEXT),
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(180.0, 12.0), egui::Sense::hover());
                    const STEPS: usize = 30;
                    let width = rect.width() / STEPS as f32;
                    for step in 0..STEPS {
                        let colour = crate::session::schooling_color(
                            level,
                            step as f32 / (STEPS - 1) as f32,
                        );
                        let left = rect.left() + width * step as f32;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(left, rect.top()),
                                egui::pos2(left + width + 0.5, rect.bottom()),
                            ),
                            0.0,
                            egui::Color32::from_rgb(colour.0[0], colour.0[1], colour.0[2]),
                        );
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", low * 100.0))
                                .size(12.0)
                                .color(theme::TEXT),
                        );
                        ui.add_space((rect.width() - 64.0).max(0.0));
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", high * 100.0))
                                .size(12.0)
                                .color(theme::TEXT),
                        );
                    });
                });
        });
}

/// The row of controls, and the circle seated in the middle of it.
///
/// A panel with a transparent frame rather than a floating area. There is no
/// bar drawn — the map runs to the bottom edge behind it — but a panel is what
/// makes the controls actually take their own clicks. A floating area does not
/// register for egui's hit test here, so every press on a button went through
/// to the map underneath as well: opening Building would deselect whatever
/// province had just been clicked, because the same press landed on the sea.
///
/// The panel is tall enough to hold the circle whole, which is what lets the
/// circle stand proud of the row without being clipped.
fn bar_row(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::bottom("command bar")
        .exact_size(CIRCLE_DIAMETER + BAR_MARGIN * 2.0)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let full = ui.available_width();
                let sides = BUTTON_WIDTH * 2.0 + ui.spacing().item_spacing.x * 2.0;
                let margin = ((full - sides * 2.0 - CIRCLE_DIAMETER) * 0.5).max(0.0);
                ui.add_space(margin);

                slot(ui, bar, Panel::Population, "Population");
                slot(ui, bar, Panel::Budget, "Budget");
                map_mode_button(ui, session, bar);
                slot(ui, bar, Panel::Production, "Production");
                slot(ui, bar, Panel::Building, "Building");
            });
        });
}

/// The column of controls down the left edge.
///
/// A transparent panel for the same reason the bottom row is one: a floating
/// area does not take its own clicks in this build, so every press would land
/// on the map behind it and deselect whatever the player had just chosen.
fn side_column(ui: &mut egui::Ui, bar: &mut CommandBar) {
    egui::Panel::left("side column")
        .exact_size(SIDE_BUTTON_WIDTH + SIDE_MARGIN * 2.0)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            ui.add_space(SIDE_MARGIN);
            ui.horizontal(|ui| {
                ui.add_space(SIDE_MARGIN);
                ui.vertical(|ui| {
                    side_slot(ui, bar, Panel::Market, "Market");
                });
            });
        });
}

/// One control in the left column.
fn side_slot(ui: &mut egui::Ui, bar: &mut CommandBar, panel: Panel, label: &str) {
    let open = bar.open == panel;
    let button = egui::Button::new(egui::RichText::new(label).size(14.0).color(if open {
        theme::BACKGROUND
    } else {
        theme::TEXT
    }))
    .fill(if open {
        theme::ACCENT
    } else {
        theme::PANEL_RAISED
    })
    .stroke(egui::Stroke::new(1.0, theme::BORDER))
    .min_size(egui::vec2(SIDE_BUTTON_WIDTH, BUTTON_HEIGHT));

    if ui.add(button).clicked() {
        bar.toggle(panel);
    }
}

/// One of the four square controls.
fn slot(ui: &mut egui::Ui, bar: &mut CommandBar, panel: Panel, label: &str) {
    let open = bar.open == panel;
    let button = egui::Button::new(egui::RichText::new(label).size(14.0).color(if open {
        theme::BACKGROUND
    } else {
        theme::TEXT
    }))
    .fill(if open {
        theme::ACCENT
    } else {
        theme::PANEL_RAISED
    })
    .stroke(egui::Stroke::new(1.0, theme::BORDER))
    .min_size(egui::vec2(BUTTON_WIDTH, BUTTON_HEIGHT));

    if ui.add(button).clicked() {
        bar.toggle(panel);
    }
}

/// The round map-mode control in the middle of the row.
fn map_mode_button(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(CIRCLE_DIAMETER, CIRCLE_DIAMETER),
        egui::Sense::click(),
    );
    let centre = rect.center();
    let radius = CIRCLE_DIAMETER * 0.5;

    let open = bar.open == Panel::MapModes;
    let fill = if open {
        theme::ACCENT
    } else if response.hovered() {
        theme::BORDER
    } else {
        theme::PANEL_RAISED
    };
    let painter = ui.painter();
    painter.circle_filled(centre, radius, fill);
    painter.circle_stroke(centre, radius, egui::Stroke::new(1.5, theme::BORDER));
    painter.text(
        centre,
        egui::Align2::CENTER_CENTER,
        session.map_mode.label(),
        egui::FontId::proportional(13.0),
        if open { theme::BACKGROUND } else { theme::TEXT },
    );

    if response.clicked() {
        bar.toggle(Panel::MapModes);
    }
}

/// The map-mode list, expanding upward out of the circle.
///
/// A floating column above the circle rather than a bar across the screen: the
/// choice is one click and belongs next to the control that opened it, and a
/// full-width strip for six short labels would be mostly empty.
fn map_mode_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    // The hierarchy modes need the province layer; without it they would show
    // an empty overlay, so they are disabled rather than silently doing
    // nothing.
    let has_provinces = session.world.provinces.is_some();
    let lift = bar.lift() + 6.0;

    egui::Area::new(egui::Id::new("map mode list"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -lift))
        .movable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(10, 10))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        for mode in MapMode::ALL {
                            let available = has_provinces || !mode.uses_overlay();
                            let selected = session.map_mode == mode;
                            let response = ui.add_enabled(
                                available,
                                egui::Button::new(
                                    egui::RichText::new(mode.label()).size(14.0).color(
                                        if selected {
                                            theme::BACKGROUND
                                        } else {
                                            theme::TEXT
                                        },
                                    ),
                                )
                                .fill(if selected {
                                    theme::ACCENT
                                } else {
                                    theme::PANEL_RAISED
                                })
                                .min_size(egui::vec2(BUTTON_WIDTH, BUTTON_HEIGHT)),
                            );
                            if response.clicked() {
                                actions.push(Action::SetMapMode(mode));
                                bar.close();
                            }
                            if !available {
                                response.on_hover_text("No province map is loaded");
                            }
                        }
                    });
                });
        });
}

/// The building panel, opened across the full width of the screen.
fn building_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    egui::Panel::bottom("building panel")
        .exact_size(BUILDING_PANEL_HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(20, 14)),
        )
        .show(ui, |ui| {
            let details = session.selection_details();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Building")
                        .size(15.0)
                        .color(theme::TEXT)
                        .strong(),
                );
                if let Some(details) = &details {
                    ui.label(
                        egui::RichText::new(format!("— {}", details.state))
                            .size(14.0)
                            .color(theme::TEXT_DIM),
                    );
                    // The number that decides everything else on this panel.
                    // Labour does not travel, so this is what *this state* can
                    // build with — in any of its provinces — and the site count
                    // is what it is split by.
                    let labour = details.industry.labour;
                    ui.label(
                        egui::RichText::new(if labour <= 0.0 {
                            "· no construction — no capital, no public works".to_owned()
                        } else if details.industry.sites > 0 {
                            format!(
                                "· {labour:.0} labour across {} sites",
                                details.industry.sites
                            )
                        } else {
                            format!("· {labour:.0} labour, nothing under way")
                        })
                        .size(12.0)
                        .color(if labour <= 0.0 {
                            theme::DANGER
                        } else {
                            theme::TEXT_DIM
                        }),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        bar.close();
                    }
                    if let Some(details) = &details {
                        ui.label(
                            egui::RichText::new(details.industry.treasury.to_string())
                                .size(15.0)
                                .color(if details.industry.treasury.is_negative() {
                                    theme::DANGER
                                } else {
                                    theme::ACCENT
                                })
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new("Treasury")
                                .size(13.0)
                                .color(theme::TEXT_DIM),
                        );
                    }
                });
            });
            ui.add_space(10.0);

            let Some(details) = details else {
                ui.label(
                    egui::RichText::new(
                        "Select a province. Buildings are built against that \
                             province's own land, coast and wild country.",
                    )
                    .size(14.0)
                    .color(theme::TEXT_DIM)
                    .italics(),
                );
                return;
            };

            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let industry = &details.industry;
                    // Fields and pastures share one pool, so both cards show the
                    // same remaining figure — which is the point of a shared
                    // pool, and worth showing plainly rather than hiding.
                    let land_free = industry
                        .pools
                        .productive_land
                        .saturating_sub(industry.land_used);
                    let marine_free = industry
                        .pools
                        .marine_space
                        .saturating_sub(industry.marine_used);
                    let wild_free = industry
                        .pools
                        .wilderness
                        .saturating_sub(industry.wilderness_used);

                    // How far past the safe figure each kind can still be
                    // pushed. Only hunting has any: every other pool is a wall.
                    let beyond = |building: Building| match building {
                        Building::HuntingPost if industry.game > 0 => {
                            moc_core::IndustryLedger::capacity(building, industry.pools)
                                .saturating_sub(industry.wilderness_used)
                                .saturating_sub(wild_free)
                        }
                        _ => 0,
                    };

                    for building in Building::ALL {
                        // Not merely disabled — absent. A drill in 1836 is not
                        // a thing the player cannot afford, it is a thing that
                        // has not been invented, and the tech tree is where it
                        // belongs until it has.
                        if !industry.available.contains(&building) {
                            continue;
                        }
                        let standing = industry
                            .standing
                            .iter()
                            .find(|(kind, _)| *kind == building)
                            .map_or(0, |(_, count)| *count);
                        let (room, note) = match building {
                            Building::Field | Building::Pasture => (
                                land_free,
                                format!(
                                    "{} of {} land used",
                                    industry.land_used, industry.pools.productive_land
                                ),
                            ),
                            Building::Fishery => (
                                marine_free,
                                format!(
                                    "{} of {} sea used",
                                    industry.marine_used, industry.pools.marine_space
                                ),
                            ),
                            // Wilderness is its own pool, and the only one that
                            // is a threshold rather than a wall. The figure
                            // shown is what the land will bear; a player may
                            // build past it, and the note says so plainly
                            // rather than hiding it behind a refusal.
                            Building::HuntingPost => (
                                // Empty country is not huntable country. A post
                                // with nothing in range would be buildable and
                                // impossible to specialise to anything.
                                if industry.game == 0 { 0 } else { wild_free },
                                if industry.game == 0 {
                                    "nothing worth hunting here".to_owned()
                                } else if industry.stocks.iter().any(|(name, level)| name != "Wood" && *level < 0.6) {
                                    let worst = industry
                                        .stocks
                                        .iter()
                                        .find(|(name, _)| name != "Wood")
                                        .map(|(name, level)| format!("{name} down to {:.0}%", level * 100.0))
                                        .unwrap_or_default();
                                    format!(
                                        "{} of {} sustainable \u{b7} {worst}",
                                        industry.wilderness_used, industry.pools.wilderness
                                    )
                                } else if industry.over_hunting > 0 {
                                    format!(
                                        "{} posts over what the land bears · \
                                         the game here is being hunted out",
                                        industry.over_hunting
                                    )
                                } else {
                                    format!(
                                        "{} of {} sustainable · {} species",
                                        industry.wilderness_used,
                                        industry.pools.wilderness,
                                        industry.game
                                    )
                                },
                            ),
                            // A lumber camp lives on standing forest, which is
                            // there only where the climate grows trees, and which
                            // the camps can use up.
                            Building::LumberCamp => {
                                let forest = industry.pools.forest;
                                let used = standing;
                                let left = industry
                                    .stocks
                                    .iter()
                                    .find(|(name, _)| name == "Wood")
                                    .map(|(_, level)| *level);
                                (
                                    forest.saturating_sub(used),
                                    if forest == 0 {
                                        "no forest here".to_owned()
                                    } else if let Some(level) = left {
                                        format!(
                                            "{used} of {forest} forest used \u{b7} {:.0}% of the trees left",
                                            level * 100.0
                                        )
                                    } else {
                                        format!("{used} of {forest} forest used")
                                    },
                                )
                            }
                            // Mines and quarries are limited by what is under
                            // the province: the combined size of the deposits
                            // this kind of building can actually work.
                            Building::SurfaceMine
                            | Building::Mineshaft
                            | Building::BoreWell
                            | Building::OilWell
                            | Building::Quarry => {
                                let capacity = industry.pools.for_building(building);
                                (
                                    capacity.saturating_sub(standing),
                                    if capacity == 0 {
                                        "nothing here this can work".to_owned()
                                    } else {
                                        format!("{standing} of {capacity} deposit slots used")
                                    },
                                )
                            }
                            // These run on what is brought to them, not on
                            // anything the map has, so there is no ceiling to
                            // show. What stops a thousandth is the price.
                            Building::OilPress
                            | Building::PublicWorks
                            | Building::School
                            | Building::Smelter
                            | Building::FossilPowerPlant
                            | Building::RenewablePowerPlant
                            | Building::NuclearPowerPlant
                            | Building::Substation => (
                                u32::MAX,
                                if building == Building::PublicWorks {
                                    "adds labour to the whole state".to_owned()
                                } else if building == Building::School {
                                    "teaches whoever is a level below".to_owned()
                                } else if building == Building::Substation {
                                    let power = session.power_here(details.province);
                                    format!(
                                        "{} levels pass {:.0} a week; wired to {}",
                                        power.levels,
                                        power.capacity,
                                        if power.links.is_empty() {
                                            "nothing yet".to_owned()
                                        } else {
                                            power.links.join(", ")
                                        }
                                    )
                                } else if matches!(
                                    building,
                                    Building::FossilPowerPlant
                                        | Building::RenewablePowerPlant
                                        | Building::NuclearPowerPlant
                                ) {
                                    let power = session.power_here(details.province);
                                    if power.price > 0.0 {
                                        format!(
                                            "electricity here {:.1} a unit; {:.0} wanted, {:.0} to use",
                                            power.price, power.wanted, power.made
                                        )
                                    } else {
                                        "limited by its inputs, not the map".to_owned()
                                    }
                                } else {
                                    "limited by its inputs, not the map".to_owned()
                                },
                            ),
                        };
                        let price = industry
                            .prices
                            .iter()
                            .find(|(kind, _)| *kind == building)
                            .map(|(_, price)| *price)
                            .unwrap_or(moc_core::Money::ZERO);
                        building_card(
                            ui,
                            building,
                            standing,
                            room,
                            beyond(building),
                            &note,
                            price,
                            industry.treasury,
                            session,
                            bar,
                            actions,
                        );
                    }
                });
            });
        });
}

/// What the country can produce, and what makes each of it.
///
/// Nothing is produced yet — no building ticks — so this deliberately shows the
/// *shape* of the economy rather than invented numbers: every good, grouped by
/// what it is for, and what would have to be built and specialised to get it.
/// That is the part worth checking now, and it is what a quantity column will
/// hang off when there is anything to count.
fn market_panel(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::left("market panel")
        .exact_size(MARKET_PANEL_WIDTH)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(18, 14)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Market")
                        .size(15.0)
                        .color(theme::TEXT)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        bar.close();
                    }
                });
            });
            let market = session.market();
            let running = market.is_some_and(moc_core::Market::has_run);
            ui.label(
                egui::RichText::new(if running {
                    "Supply and demand for the week just closed, and what the price did \
                     about it."
                } else {
                    "No week has closed yet. Every price here is a starting price and \
                     nothing has been made or wanted."
                })
                .size(12.0)
                .color(theme::TEXT_DIM)
                .italics(),
            );

            // Anything that could not pay for its inputs is the first thing a
            // player needs told, because the symptom is simply nothing coming
            // out and the cause is invisible otherwise.
            if let Some(market) = market {
                let catalogue = session.catalogue();
                for idled in market.idle() {
                    let product = catalogue
                        .get(idled.product)
                        .map(|good| good.name.as_str())
                        .unwrap_or("something");
                    ui.label(
                        egui::RichText::new(format!(
                            "{} × {} idle — {product} does not pay its way at today's prices, so nobody works there",
                            idled.count,
                            idled.building.name()
                        ))
                        .size(11.0)
                        .color(theme::DANGER),
                    );
                }
            }
            if let Some(market) = market.filter(|market| market.has_run()) {
                diet_summary(ui, market);
                schooling_summary(ui, market, session.catalogue());
            }
            ui.add_space(10.0);

            let catalogue = session.catalogue();
            // The scroll bar overlays the content rather than displacing it, so
            // the right-aligned source list has to be told to stop short of it
            // or the last word of every row is shaved off.
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                let mut category = "";
                for good in catalogue.goods() {
                    // Education and the ways of making electricity are not sold: they
                    // name what a school or a power plant is set to.
                    if !good.is_traded() {
                        continue;
                    }
                    if good.category != category {
                        category = &good.category;
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(category.replace('_', " ").to_uppercase())
                                .size(11.0)
                                .color(theme::ACCENT)
                                .strong(),
                        );
                        ui.add_space(2.0);
                    }
                    market_row(ui, session, good, market);
                }
            });
        });
}

/// How well the country ate this week: energy, and which nutrients ran short.
///
/// Hunger here is a measurement, not yet a death toll — the population is held
/// still while the economy is being built — so it reads as how many people the
/// week's food would have left hungry.
fn diet_summary(ui: &mut egui::Ui, market: &moc_core::Market) {
    let nutrition = market.nutrition();
    if !nutrition.measured {
        return;
    }
    ui.add_space(6.0);
    let hunger = (1.0 - nutrition.energy).clamp(0.0, 1.0);
    let (text, colour) = if hunger < 0.02 {
        ("Fed".to_owned(), theme::ACCENT)
    } else {
        (
            format!("{:.0}% of people go hungry", hunger * 100.0),
            theme::DANGER,
        )
    };
    ui.label(
        egui::RichText::new(format!("Diet — {text}"))
            .size(12.0)
            .color(colour)
            .strong(),
    );
    let short: Vec<String> = moc_core::economy::Nutrient::ALL
        .iter()
        .filter(|nutrient| nutrition.cover[nutrient.index()] < 0.999)
        .map(|nutrient| {
            format!(
                "{} {:.0}%",
                nutrient.name().to_lowercase(),
                nutrition.cover[nutrient.index()] * 100.0
            )
        })
        .collect();
    if !short.is_empty() {
        ui.label(
            egui::RichText::new(format!("Short of: {}", short.join(", ")))
                .size(11.0)
                .color(theme::DANGER),
        );
    }
    income_classes(ui, market);
}

/// How far through school the country's people are.
fn schooling_summary(
    ui: &mut egui::Ui,
    market: &moc_core::Market,
    catalogue: &moc_core::Catalogue,
) {
    if catalogue.education().is_none() {
        return;
    }
    let share = market.education(catalogue);
    let text: Vec<String> = moc_core::Level::ALL
        .iter()
        .filter(|level| share[level.index()] >= 0.0005)
        .map(|level| format!("{} {:.1}%", level.name(), share[level.index()] * 100.0))
        .collect();
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(format!("Schooling — {}", text.join(", ")))
            .size(11.0)
            .color(theme::TEXT_DIM),
    );
}

/// The country's people by income tier, poorest first.
///
/// Each row is one tier: where it stands at home and in the world (1 to 9, 5
/// the middle), how many people, what a head earns in a week, and how well that
/// tier ate.
fn income_classes(ui: &mut egui::Ui, market: &moc_core::Market) {
    let classes = market.classes();
    if classes.is_empty() {
        return;
    }
    let people: u64 = classes.iter().map(|class| class.headcount).sum();
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Income — home tier / world tier")
            .size(11.0)
            .color(theme::TEXT_DIM),
    );
    for class in classes {
        let share = if people == 0 {
            0.0
        } else {
            class.headcount as f64 / people as f64 * 100.0
        };
        let hungry = class.nutrition.hungry();
        let colour = if hungry >= 0.02 {
            theme::DANGER
        } else {
            theme::TEXT
        };
        ui.label(
            egui::RichText::new(format!(
                "{} / {}  {:.0}% of people  {:.5} GSC/wk{}",
                class.tier,
                class.global_tier,
                share,
                class.income,
                if hungry >= 0.02 {
                    format!("  {:.0}% hungry", hungry * 100.0)
                } else if class.self_sufficient {
                    "  homesteads".to_owned()
                } else {
                    String::new()
                }
            ))
            .size(11.0)
            .color(colour),
        );
    }
}

/// One good: what the week did to it, or where it would come from.
///
/// Before the first pulse there are no figures worth showing, so the row falls
/// back to naming what produces the good — which is the useful thing to know
/// when deciding what to build, and is what the panel showed before the market
/// existed at all.
fn market_row(
    ui: &mut egui::Ui,
    session: &GameSession,
    good: &moc_core::Good,
    market: Option<&moc_core::Market>,
) {
    let catalogue = session.catalogue();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(&good.name)
                .size(13.0)
                .color(theme::TEXT),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            match market.filter(|market| market.has_run()) {
                Some(market) => {
                    let quote = market.quote(good.id);
                    // Coloured against the price of an ordinary building-week,
                    // which is the only fixed point the market has: above it
                    // the good is scarce here, below it there is more than
                    // anyone wants.
                    let colour = if !quote.traded() {
                        theme::TEXT_DIM
                    } else if quote.price > moc_core::market::EQUILIBRIUM_PRICE * 1.25 {
                        theme::DANGER
                    } else if quote.price < moc_core::market::EQUILIBRIUM_PRICE * 0.8 {
                        theme::ACCENT
                    } else {
                        theme::TEXT
                    };
                    ui.label(
                        egui::RichText::new(if quote.traded() {
                            format!("{:.2}", quote.price)
                        } else {
                            "untraded".to_owned()
                        })
                        .size(12.0)
                        .color(colour),
                    );
                    ui.add_space(8.0);
                    // Nothing made and nothing wanted is the ordinary case for
                    // most of a catalogue this size; saying "0 / 0" for two
                    // hundred rows buries the handful that matter.
                    let flow = if quote.supply == 0.0 && quote.demand == 0.0 {
                        "—".to_owned()
                    } else {
                        format!("{:.1} / {:.1}", quote.supply, quote.demand)
                    };
                    ui.label(egui::RichText::new(flow).size(11.0).color(theme::TEXT_DIM));
                }
                None => {
                    let sources = sources_of(catalogue, good);
                    let note = if !sources.is_empty() {
                        let mut listed = sources.clone();
                        listed.truncate(3);
                        let more = sources.len() - listed.len();
                        let mut text = listed.join(", ");
                        if more > 0 {
                            text.push_str(&format!(" +{more}"));
                        }
                        text
                    } else if !good.methods.is_empty() {
                        good.methods
                            .iter()
                            .map(|method| method.building.name())
                            .collect::<Vec<_>>()
                            .join(", ")
                    } else {
                        "nothing yet".to_owned()
                    };
                    ui.label(egui::RichText::new(note).size(11.0).color(theme::TEXT_DIM));
                }
            }
        });
    });
}

/// Everything whose production yields this good, by name.
///
/// Sources rather than buildings, because "wool" is answered far better by
/// "sheep, alpacas, yaks" than by "a pasture".
fn sources_of<'a>(catalogue: &'a moc_core::Catalogue, good: &moc_core::Good) -> Vec<&'a str> {
    let mut sources: Vec<&str> = Vec::new();
    for source in catalogue.goods() {
        if source.id == good.id {
            continue;
        }
        for method in &source.methods {
            if catalogue
                .outputs_of(source.id, method.building)
                .iter()
                .any(|output| output.good == good.id)
                && !sources.contains(&source.name.as_str())
            {
                sources.push(&source.name);
            }
        }
    }
    sources
}

/// One building's card in the panel.
#[allow(clippy::too_many_arguments)]
fn building_card(
    ui: &mut egui::Ui,
    building: Building,
    standing: u32,
    room: u32,
    // How many more can be built past the safe figure, at a cost. Hunting
    // only — saying "no room" for a hunting post at exactly the sustainable
    // level would be a plain lie, since one more can always go up.
    beyond: u32,
    note: &str,
    price: moc_core::Money,
    treasury: moc_core::Money,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    egui::Frame::new()
        .fill(theme::PANEL_RAISED)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.set_width(168.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(building.name())
                        .size(14.0)
                        .color(theme::TEXT)
                        .strong(),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("{standing} built"))
                        .size(20.0)
                        .color(theme::TEXT),
                );
                ui.label(
                    egui::RichText::new(if room == u32::MAX {
                        "no limit".to_owned()
                    } else if room > 0 {
                        format!("room for {room} more")
                    } else if beyond > 0 {
                        "at the safe limit".to_owned()
                    } else {
                        "no room".to_owned()
                    })
                    .size(13.0)
                    .color(if room > 0 {
                        theme::ACCENT
                    } else {
                        theme::TEXT_DIM
                    }),
                );
                if beyond > 0 {
                    // Worded so it reads correctly either side of the line: the
                    // extra posts come *after* the safe ones while any remain,
                    // and are the only ones on offer once none do.
                    ui.label(
                        egui::RichText::new(if room > 0 {
                            format!("then {beyond} more, against the herd")
                        } else {
                            format!("{beyond} more, against the herd")
                        })
                        .size(12.0)
                        .color(theme::DANGER),
                    );
                }
                ui.add_space(4.0);
                // Priced in red when the treasury will not cover one, so the
                // reason a building cannot go up is visible without trying.
                let affordable = treasury.covers(price);
                ui.label(
                    egui::RichText::new(format!("{price} each"))
                        .size(13.0)
                        .color(if affordable {
                            theme::TEXT_DIM
                        } else {
                            theme::DANGER
                        }),
                );
                ui.label(
                    egui::RichText::new(note)
                        .size(12.0)
                        .color(theme::TEXT_DIM)
                        .italics(),
                );

                // What is already on the way, which is the difference between
                // "nothing here" and "three of them arriving in a month".
                let Some(province) = session.selected_province() else {
                    return;
                };
                if let Some(plot) = session.plot_at(province) {
                    let under_way: Vec<f32> = session
                        .under_construction(plot, building)
                        .into_iter()
                        .collect();
                    if !under_way.is_empty() {
                        let best = under_way.iter().cloned().fold(0.0f32, f32::max);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} building, nearest {:.0}%",
                                under_way.len(),
                                best * 100.0
                            ))
                            .size(12.0)
                            .color(theme::ACCENT),
                        );
                    }
                }
                // How the buildings of this kind stand divided among what they make: three
                // presses on olive oil, two on sunflower, one not set to anything yet.
                let groups = session.building_groups(province, building);
                if !groups.is_empty() {
                    let line: Vec<String> = groups
                        .iter()
                        .map(|group| {
                            if group.good.is_none() {
                                format!("{} idle", group.count)
                            } else if group.ways.is_empty() {
                                format!("{} \u{d7} {}", group.count, group.name)
                            } else {
                                format!("{} \u{d7} {} ({})", group.count, group.name, group.ways)
                            }
                        })
                        .collect();
                    ui.label(
                        egui::RichText::new(line.join(" \u{b7} "))
                            .size(12.0)
                            .color(theme::TEXT),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    // Room is the sustainable figure; `beyond` is what a
                    // hunting post can take past it. Either one means the
                    // button does something.
                    let buildable = (room > 0 || beyond > 0) && affordable;
                    if building == Building::Substation {
                        // A substation is built toward a neighbour: the click on the
                        // map says which.
                        if session.placing_substation == Some(province) {
                            ui.label(
                                egui::RichText::new("Click a neighbouring province")
                                    .size(12.0)
                                    .color(theme::ACCENT),
                            );
                            if ui.button("Cancel").clicked() {
                                actions.push(Action::CancelPlacing);
                            }
                        } else {
                            if ui
                                .add_enabled(buildable, egui::Button::new("Build…"))
                                .on_hover_text("Choose the neighbouring province to wire it to")
                                .clicked()
                            {
                                actions.push(Action::PlaceSubstation(province));
                            }
                            // Capacity on a line that is already there needs no new
                            // direction.
                            if !session.power_neighbours(province).is_empty()
                                && ui
                                    .add_enabled(buildable, egui::Button::new("+ level"))
                                    .on_hover_text("Another level on the lines already here")
                                    .clicked()
                            {
                                actions.push(Action::Build(province, building, 1));
                            }
                        }
                    } else if ui
                        .add_enabled(buildable, egui::Button::new("Build"))
                        .clicked()
                    {
                        actions.push(Action::Build(province, building, 1));
                    }
                    // A building that has gone up and been set to nothing is a
                    // shed: the market skips it entirely. This is the control
                    // that makes it a wheat field. A substation is never set to
                    // anything: it has only the one thing to do.
                    let idle = if building == Building::Substation {
                        0
                    } else {
                        session.idle_count(province, building)
                    };
                    let label = if idle > 0 {
                        format!("Set {idle}")
                    } else {
                        "Set".to_owned()
                    };
                    if building != Building::Substation
                        && ui.add_enabled(idle > 0, egui::Button::new(label)).clicked()
                    {
                        bar.expanded = if bar.expanded == Some(building) {
                            None
                        } else {
                            Some(building)
                        };
                    }
                    // Splitting what they make between several things, and putting it
                    // back together.
                    if building != Building::Substation
                        && !groups.is_empty()
                        && ui
                            .button("Groups")
                            .on_hover_text(
                                "Split these buildings between things, adjust them or merge them",
                            )
                            .clicked()
                    {
                        bar.groups_open = if bar.groups_open == Some(building) {
                            None
                        } else {
                            Some(building)
                        };
                        bar.split = None;
                    }
                    // How the buildings are worked, for the kinds that have more
                    // than one way.
                    let groups = session.mode_groups(province, building);
                    if !groups.is_empty()
                        && ui
                            .button("Modes")
                            .on_hover_text("How these buildings are worked")
                            .clicked()
                    {
                        bar.modes_open = if bar.modes_open == Some(building) {
                            None
                        } else {
                            Some(building)
                        };
                    }
                });

                if bar.groups_open == Some(building) {
                    ui.add_space(4.0);
                    groups_panel(ui, session, bar, actions, province, building);
                }

                if bar.modes_open == Some(building) {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(120.0)
                        .id_salt(("modes", building.key()))
                        .show(ui, |ui| {
                            for group in session.mode_groups(province, building) {
                                ui.label(
                                    egui::RichText::new({
                                        let base = if group.axis.is_empty() {
                                            format!("{} × {}", group.count, group.good_name)
                                        } else {
                                            format!(
                                                "{} × {} \u{b7} {}",
                                                group.count, group.good_name, group.axis
                                            )
                                        };
                                        if group.mixed {
                                            format!("{base} (worked differently: pick one to make them alike)")
                                        } else {
                                            base
                                        }
                                    })
                                    .size(12.0)
                                    .strong(),
                                );
                                for option in &group.options {
                                    let label = if option.current {
                                        format!("● {}", option.name)
                                    } else {
                                        option.name.clone()
                                    };
                                    let button = ui.add_enabled(
                                        option.needs.is_none() && !option.current,
                                        egui::Button::new(label).small(),
                                    );
                                    let hover = match &option.needs {
                                        Some(tech) => format!(
                                            "{}\n{}\nNeeds {tech}",
                                            option.description, option.summary
                                        ),
                                        None => {
                                            format!("{}\n{}", option.description, option.summary)
                                        }
                                    };
                                    if button.on_hover_text(hover).clicked() {
                                        actions.push(Action::SetMode(
                                            province,
                                            building,
                                            group.good.clone(),
                                            option.key.clone(),
                                        ));
                                    }
                                }
                            }
                        });
                }

                // The lines out of this province, each of which can be taken out or
                // pointed somewhere else.
                if building == Building::Substation {
                    let redirecting = session.redirecting_link;
                    for other in session.power_neighbours(province) {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "→ {}",
                                    session.province_name(other).unwrap_or("?")
                                ))
                                .size(12.0),
                            );
                            if redirecting == Some((province, other)) {
                                ui.label(
                                    egui::RichText::new("click a province")
                                        .size(11.0)
                                        .color(theme::ACCENT),
                                );
                                if ui.small_button("Cancel").clicked() {
                                    actions.push(Action::CancelPlacing);
                                }
                            } else {
                                if ui
                                    .small_button("Redirect")
                                    .on_hover_text("Run this line to another neighbouring province")
                                    .clicked()
                                {
                                    actions.push(Action::RedirectLink(province, other));
                                }
                                if ui
                                    .small_button("Remove")
                                    .on_hover_text("Take this line out of the grid")
                                    .clicked()
                                {
                                    actions.push(Action::RemoveLink(province, other));
                                }
                            }
                        });
                    }
                }

                if bar.expanded == Some(building) {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(60.0)
                        .id_salt(building.key())
                        .show(ui, |ui| {
                            let options = session.options_for(province, building);
                            if options.is_empty() {
                                ui.label(
                                    egui::RichText::new("nothing this ground will give")
                                        .size(11.0)
                                        .color(theme::TEXT_DIM)
                                        .italics(),
                                );
                            }
                            for (key, name) in options {
                                if ui.small_button(&name).clicked() {
                                    actions.push(Action::Specialise(province, building, key, 1));
                                }
                            }
                        });
                }
            });
        });
}

/// The groups one kind of building is divided into, with what can be done to each: take one
/// out or put one in, split some of it off to another thing or another way of working, or
/// merge it into another group.
///
/// A group is the buildings set to one thing *and* worked one way, so three logging camps on
/// coal and one on oil are two groups of wood, and the second is made by splitting one camp
/// off to the same thing with another tool.
fn groups_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
) {
    let groups = session.building_groups(province, building);
    let options = session.options_for(province, building);
    let idle = groups
        .iter()
        .find(|group| group.good.is_none())
        .map_or(0, |group| group.count);
    let label_of = |group: &crate::session::BuildingGroup| {
        if group.ways.is_empty() {
            format!("{} \u{d7} {}", group.count, group.name)
        } else {
            format!(
                "{} \u{d7} {} \u{b7} {}",
                group.count, group.name, group.ways
            )
        }
    };
    let mut close_split = false;
    egui::ScrollArea::vertical()
        .max_height(190.0)
        .id_salt(("groups", building.key()))
        .show(ui, |ui| {
            for group in &groups {
                let here = group.at();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(label_of(group)).size(12.0).strong());
                    if group.good.is_some() {
                        if ui
                            .small_button("\u{2212}")
                            .on_hover_text("Take one out of this group, to idle")
                            .clicked()
                        {
                            actions.push(Action::MoveBuildings(
                                province,
                                building,
                                here.clone(),
                                GroupRef::default(),
                                1,
                            ));
                        }
                        if ui
                            .add_enabled(idle > 0, egui::Button::new("+").small())
                            .on_hover_text("Put one idle building into this group")
                            .clicked()
                        {
                            actions.push(Action::MoveBuildings(
                                province,
                                building,
                                GroupRef::default(),
                                here.clone(),
                                1,
                            ));
                        }
                    }
                    let splitting = bar
                        .split
                        .as_ref()
                        .is_some_and(|draft| draft.building == building && draft.from == here);
                    let label = if splitting { "Cancel" } else { "Split\u{2026}" };
                    if ui
                        .small_button(label)
                        .on_hover_text(
                            "Move some of these to something else, or work them another way",
                        )
                        .clicked()
                    {
                        bar.split = (!splitting).then(|| SplitDraft {
                            building,
                            from: here.clone(),
                            count: 1,
                            to: group.good.clone(),
                            ways: here
                                .modes
                                .split(',')
                                .filter(|key| !key.is_empty())
                                .map(str::to_owned)
                                .collect(),
                        });
                    }
                    let others: Vec<_> = groups
                        .iter()
                        .filter(|other| other.good.is_some() && other.at() != here)
                        .collect();
                    if group.good.is_some() && !others.is_empty() {
                        egui::ComboBox::from_id_salt((
                            "merge",
                            building.key(),
                            &here.good,
                            &here.modes,
                        ))
                        .selected_text("Merge into\u{2026}")
                        .show_ui(ui, |ui| {
                            for other in others {
                                if ui
                                    .selectable_label(false, label_of(other))
                                    .on_hover_text(
                                        "Move every building of this group there, to be worked \
                                             as that group is",
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::MoveBuildings(
                                        province,
                                        building,
                                        here.clone(),
                                        other.at(),
                                        group.count,
                                    ));
                                }
                            }
                        });
                    }
                });
                // The split being set up for this group: how many, to what, and how worked.
                if let Some(draft) = bar
                    .split
                    .as_mut()
                    .filter(|draft| draft.building == building && draft.from == here)
                {
                    draft.count = draft.count.clamp(1, group.count);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(14.0);
                        ui.label("Move");
                        ui.add(egui::DragValue::new(&mut draft.count).range(1..=group.count));
                        ui.label("to");
                        let chosen = match &draft.to {
                            Some(key) => options
                                .iter()
                                .find(|(candidate, _)| candidate == key)
                                .map_or_else(|| key.clone(), |(_, name)| name.clone()),
                            None => "Idle".to_owned(),
                        };
                        let before = draft.to.clone();
                        egui::ComboBox::from_id_salt(("split to", building.key()))
                            .selected_text(chosen)
                            .show_ui(ui, |ui| {
                                if group.good.is_some() {
                                    ui.selectable_value(&mut draft.to, None, "Idle");
                                }
                                for (key, name) in &options {
                                    ui.selectable_value(&mut draft.to, Some(key.clone()), name);
                                }
                            });
                        // A different thing starts worked the plain way.
                        if draft.to != before {
                            draft.ways.clear();
                        }
                        // How they are worked there: one choice for each way the building has.
                        if let Some(good) = draft.to.clone() {
                            for axis in session.ways_for(province, building, &good) {
                                if axis.options.len() < 2 {
                                    continue;
                                }
                                let keys: Vec<&str> =
                                    axis.options.iter().map(|o| o.key.as_str()).collect();
                                let in_use = axis
                                    .options
                                    .iter()
                                    .find(|option| draft.ways.contains(&option.key))
                                    .unwrap_or(&axis.options[0]);
                                ui.label(if axis.axis.is_empty() {
                                    "worked by"
                                } else {
                                    &axis.axis
                                });
                                egui::ComboBox::from_id_salt((
                                    "split ways",
                                    building.key(),
                                    &axis.axis,
                                ))
                                .selected_text(in_use.name.clone())
                                .show_ui(ui, |ui| {
                                    for (index, option) in axis.options.iter().enumerate() {
                                        let picked = option.key == in_use.key;
                                        let hover = match &option.needs {
                                            Some(tech) => format!(
                                                "{}\n{}\nNeeds {tech}",
                                                option.description, option.summary
                                            ),
                                            None => {
                                                format!(
                                                    "{}\n{}",
                                                    option.description, option.summary
                                                )
                                            }
                                        };
                                        let response = ui
                                            .add_enabled(
                                                option.needs.is_none(),
                                                egui::Button::selectable(
                                                    picked,
                                                    option.name.clone(),
                                                ),
                                            )
                                            .on_hover_text(hover)
                                            .on_disabled_hover_text(format!(
                                                "Needs {}",
                                                option.needs.clone().unwrap_or_default()
                                            ));
                                        if response.clicked() {
                                            draft.ways.retain(|key| !keys.contains(&key.as_str()));
                                            if index > 0 {
                                                draft.ways.push(option.key.clone());
                                            }
                                        }
                                    }
                                });
                            }
                        }
                        // Moving a group to exactly where it already is, or idle ones to
                        // idle, is nothing at all.
                        let target = draft.target();
                        let ready = target != here && !(group.good.is_none() && draft.to.is_none());
                        if ui.add_enabled(ready, egui::Button::new("Move")).clicked() {
                            actions.push(Action::MoveBuildings(
                                province,
                                building,
                                here.clone(),
                                target,
                                draft.count,
                            ));
                            close_split = true;
                        }
                    });
                }
            }
        });
    if close_split {
        bar.split = None;
    }
}

/// A panel that is only a label so far.
///
/// Shown rather than left out so the bar's proportions can be judged with all
/// five controls doing something, and so it is obvious which are still empty.
fn placeholder_panel(ui: &mut egui::Ui, bar: &mut CommandBar, panel: Panel) {
    let (title, blurb) = match panel {
        Panel::Population => (
            "Population",
            "Demographics. The map already carries head-counts for every province, \
             summed to states, regions, countries and continents.",
        ),
        Panel::Budget => (
            "Budget",
            "Treasury, income and spending. This is what will give a building a cost, \
             and so make putting one up a decision rather than a formality.",
        ),
        Panel::Production => (
            "Production",
            "What the buildings make, and what the country consumes. The other half of \
             Building: allocate a pool there, see what comes out here.",
        ),
        _ => ("", ""),
    };

    egui::Panel::bottom("placeholder panel")
        .exact_size(PLACEHOLDER_PANEL_HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(20, 14)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .size(15.0)
                        .color(theme::TEXT)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        bar.close();
                    }
                });
            });
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(blurb)
                    .size(14.0)
                    .color(theme::TEXT_DIM)
                    .italics(),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Not built yet.")
                    .size(13.0)
                    .color(theme::ACCENT),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_starts_with_nothing_open() {
        assert_eq!(CommandBar::default().open, Panel::None);
    }

    #[test]
    fn clicking_the_open_panel_again_closes_it() {
        let mut bar = CommandBar::default();
        bar.toggle(Panel::Building);
        assert_eq!(bar.open, Panel::Building);
        bar.toggle(Panel::Building);
        assert_eq!(bar.open, Panel::None);
    }

    #[test]
    fn opening_a_second_panel_replaces_the_first() {
        // Only one can be open: they all occupy the same strip above the bar,
        // so two at once would stack and push the bar off the screen.
        let mut bar = CommandBar::default();
        bar.toggle(Panel::Building);
        bar.toggle(Panel::MapModes);
        assert_eq!(bar.open, Panel::MapModes);
    }

    #[test]
    fn closing_works_from_any_panel() {
        let mut bar = CommandBar::default();
        bar.toggle(Panel::Production);
        bar.close();
        assert_eq!(bar.open, Panel::None);
    }
}
