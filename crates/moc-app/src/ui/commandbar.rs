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

use super::{Action, theme};
use crate::session::{GameSession, MapMode};

/// How far the row of controls floats above the bottom of the screen.
const BAR_MARGIN: f32 = 10.0;
/// Diameter of the map-mode button. Larger than the bar is tall, which is what
/// makes it sit proud of it.
const CIRCLE_DIAMETER: f32 = 76.0;
const BUTTON_WIDTH: f32 = 132.0;
/// Heights of the panels that open along the bottom. The floating row is
/// lifted clear of whichever is showing.
const PLACEHOLDER_PANEL_HEIGHT: f32 = 120.0;
/// The Population panel has figures and bars to fit, and so is taller.
const POPULATION_PANEL_HEIGHT: f32 = 190.0;
pub(super) const MARKET_PANEL_WIDTH: f32 = 460.0;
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
    /// What the country produces. Opens down the left rather than along the
    /// bottom, because it is a list and a list wants height.
    Market,
    /// What the country imports and exports, and what the world market is asking.
    Trade,
    /// The agreements the country has and the offers on its table.
    Diplomacy,
}

/// The bar's own state: nothing but what it has open.
#[derive(Debug, Clone, Default)]
pub struct CommandBar {
    pub open: Panel,
    /// The trade the player is drafting.
    pub trade: super::trade::Draft,
    /// What the Diplomacy panel remembers: the counter-offers being typed.
    pub diplomacy: super::country::CountryPanel,
}

impl CommandBar {
    /// How far above the bottom of the screen the row of controls sits, which
    /// is what anything opening out of it has to clear.
    fn lift(&self) -> f32 {
        CIRCLE_DIAMETER
            + BAR_MARGIN * 2.0
            + match self.open {
                Panel::Population => POPULATION_PANEL_HEIGHT,
                Panel::Budget | Panel::Production => PLACEHOLDER_PANEL_HEIGHT,
                Panel::MapModes | Panel::None | Panel::Market | Panel::Trade | Panel::Diplomacy => {
                    0.0
                }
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
///
/// `buildings_active` is whether the province panel is showing its Buildings tab, which is
/// what the Building button opens.
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    buildings_active: bool,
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
    if bar.open == Panel::Trade {
        super::trade::panel(ui, session, bar, actions);
    }
    if bar.open == Panel::Diplomacy {
        diplomacy_panel(ui, session, bar, actions);
    }
    match bar.open {
        // Map modes open above the circle rather than stacking below.
        Panel::MapModes | Panel::None | Panel::Market | Panel::Trade | Panel::Diplomacy => {}
        Panel::Population => population_panel(ui, session, bar),
        other => placeholder_panel(ui, bar, other),
    }

    side_column(ui, session, bar);
    bar_row(ui, session, bar, buildings_active, actions);
    if bar.open == Panel::MapModes {
        map_mode_panel(ui, session, bar, actions);
    }
    schooling_legend(ui, session, bar);
    flow_legend(ui, session, bar);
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
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{}: share of people", level.name()))
                            .size(13.0)
                            .color(theme::text()),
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
                                .color(theme::text()),
                        );
                        ui.add_space((rect.width() - 64.0).max(0.0));
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", high * 100.0))
                                .size(12.0)
                                .color(theme::text()),
                        );
                    });
                });
        });
}

/// The key to the migration, birth rate, death rate and growth maps: the colours from one end of the scale
/// to the other, and the rates they stand for, a year per thousand people.
fn flow_legend(ui: &mut egui::Ui, session: &GameSession, bar: &CommandBar) {
    let mode = session.map_mode;
    if !mode.is_flow() {
        return;
    }
    let scale = mode.flow_scale();
    let signed = mode.flow_is_signed();
    let (title, low, middle, high) = match mode {
        MapMode::Migration => (
            "Migration: people a year per 1,000",
            "leaving",
            "level",
            "arriving",
        ),
        MapMode::BirthRate => ("Births a year per 1,000", "few", "", "many"),
        MapMode::DeathRate => ("Deaths a year per 1,000", "few", "", "many"),
        _ => (
            "Growth: people a year per 1,000",
            "shrinking",
            "level",
            "growing",
        ),
    };
    egui::Area::new(egui::Id::new("flow legend"))
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            egui::vec2(-14.0, -(bar.lift() + 14.0)),
        )
        .movable(false)
        .interactable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(title).size(13.0).color(theme::text()));
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(200.0, 12.0), egui::Sense::hover());
                    const STEPS: usize = 40;
                    let width = rect.width() / STEPS as f32;
                    for step in 0..STEPS {
                        let along = step as f64 / (STEPS - 1) as f64;
                        let rate = if signed {
                            (along * 2.0 - 1.0) * scale
                        } else {
                            along * scale
                        };
                        let colour = crate::session::flow_color(mode, rate);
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
                    let text = |ui: &mut egui::Ui, text: String| {
                        ui.label(egui::RichText::new(text).size(12.0).color(theme::text()));
                    };
                    ui.horizontal(|ui| {
                        if signed {
                            text(ui, format!("{:+.0}", -scale));
                            ui.add_space((rect.width() - 96.0).max(0.0) / 2.0);
                            text(ui, "0".to_owned());
                            ui.add_space((rect.width() - 96.0).max(0.0) / 2.0);
                            text(ui, format!("{:+.0}", scale));
                        } else {
                            text(ui, "0".to_owned());
                            ui.add_space((rect.width() - 64.0).max(0.0));
                            text(ui, format!("{scale:.0}+"));
                        }
                    });
                    ui.horizontal(|ui| {
                        text(ui, low.to_owned());
                        if !middle.is_empty() {
                            ui.add_space((rect.width() - 150.0).max(0.0) / 2.0);
                            text(ui, middle.to_owned());
                            ui.add_space((rect.width() - 150.0).max(0.0) / 2.0);
                        } else {
                            ui.add_space((rect.width() - 70.0).max(0.0));
                        }
                        text(ui, high.to_owned());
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
fn bar_row(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    buildings_active: bool,
    actions: &mut Vec<Action>,
) {
    egui::Panel::bottom("command bar")
        .exact_size(CIRCLE_DIAMETER + BAR_MARGIN * 2.0)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let full = ui.available_width();
                let sides = BUTTON_WIDTH * 2.0 + ui.spacing().item_spacing.x * 2.0;
                let margin = ((full - sides * 2.0 - CIRCLE_DIAMETER) * 0.5 - DOCK_MARGIN).max(0.0);
                ui.add_space(margin);

                // The controls sit on a dock of their own, so they read against any map
                // behind them rather than floating over it.
                dock().show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        slot(ui, bar, Panel::Population, "Population");
                        slot(ui, bar, Panel::Budget, "Budget");
                        map_mode_button(ui, session, bar);
                        slot(ui, bar, Panel::Production, "Production");
                        building_button(ui, buildings_active, actions);
                    });
                });
            });
        });
}

/// The backing behind a group of floating controls: a raised, rounded panel.
fn dock() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::panel().gamma_multiply(0.96))
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(10.0)
        .shadow(egui::epaint::Shadow {
            offset: [0, 3],
            blur: 12,
            spread: 0,
            color: egui::Color32::from_black_alpha(90),
        })
        .inner_margin(egui::Margin::same(DOCK_MARGIN as i8))
}

/// How far the controls sit in from the edge of their dock.
const DOCK_MARGIN: f32 = 8.0;

/// The Building control: it opens the Buildings tab of the province panel, so it is not a
/// panel of the bar's own.
fn building_button(ui: &mut egui::Ui, active: bool, actions: &mut Vec<Action>) {
    let button = egui::Button::new(egui::RichText::new("Building").size(14.0).color(if active {
        theme::background()
    } else {
        theme::text()
    }))
    .fill(if active {
        theme::accent()
    } else {
        theme::panel_raised()
    })
    .stroke(egui::Stroke::new(1.0, theme::border()))
    .min_size(egui::vec2(BUTTON_WIDTH, BUTTON_HEIGHT));
    if ui
        .add(button)
        .on_hover_text("Build in the selected province")
        .clicked()
    {
        actions.push(Action::ShowSidebarTab(super::hud::SidebarTab::Buildings));
    }
}

/// The column of controls down the left edge.
///
/// A transparent panel for the same reason the bottom row is one: a floating
/// area does not take its own clicks in this build, so every press would land
/// on the map behind it and deselect whatever the player had just chosen.
fn side_column(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::left("side column")
        .exact_size(SIDE_BUTTON_WIDTH + SIDE_MARGIN * 2.0 + DOCK_MARGIN * 2.0)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            ui.add_space(SIDE_MARGIN);
            ui.horizontal(|ui| {
                ui.add_space(SIDE_MARGIN);
                dock().show(ui, |ui| {
                    ui.vertical(|ui| {
                        side_slot(ui, bar, Panel::Market, "Market");
                        ui.add_space(6.0);
                        side_slot(ui, bar, Panel::Trade, "Trade");
                        ui.add_space(6.0);
                        let waiting = session.offers_waiting();
                        side_slot(
                            ui,
                            bar,
                            Panel::Diplomacy,
                            &if waiting > 0 {
                                format!("Diplomacy ({waiting})")
                            } else {
                                "Diplomacy".to_owned()
                            },
                        );
                    });
                });
            });
        });
}

/// One control in the left column.
fn side_slot(ui: &mut egui::Ui, bar: &mut CommandBar, panel: Panel, label: &str) {
    let open = bar.open == panel;
    let button = egui::Button::new(egui::RichText::new(label).size(14.0).color(if open {
        theme::background()
    } else {
        theme::text()
    }))
    .fill(if open {
        theme::accent()
    } else {
        theme::panel_raised()
    })
    .stroke(egui::Stroke::new(1.0, theme::border()))
    .min_size(egui::vec2(SIDE_BUTTON_WIDTH, BUTTON_HEIGHT));

    if ui.add(button).clicked() {
        bar.toggle(panel);
    }
}

/// One of the four square controls.
fn slot(ui: &mut egui::Ui, bar: &mut CommandBar, panel: Panel, label: &str) {
    let open = bar.open == panel;
    let button = egui::Button::new(egui::RichText::new(label).size(14.0).color(if open {
        theme::background()
    } else {
        theme::text()
    }))
    .fill(if open {
        theme::accent()
    } else {
        theme::panel_raised()
    })
    .stroke(egui::Stroke::new(1.0, theme::border()))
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
        theme::accent()
    } else if response.hovered() {
        theme::border()
    } else {
        theme::panel_raised()
    };
    let painter = ui.painter();
    painter.circle_filled(centre, radius, fill);
    painter.circle_stroke(centre, radius, egui::Stroke::new(1.5, theme::border()));
    painter.text(
        centre,
        egui::Align2::CENTER_CENTER,
        session.map_mode.label(),
        egui::FontId::proportional(13.0),
        if open {
            theme::background()
        } else {
            theme::text()
        },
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
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(10, 10))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    // Sixteen modes in two columns, so the list stays within the screen.
                    egui::Grid::new("map modes")
                        .num_columns(2)
                        .spacing(egui::vec2(6.0, 6.0))
                        .show(ui, |ui| {
                            for (index, mode) in MapMode::ALL.into_iter().enumerate() {
                                let available = has_provinces || !mode.uses_overlay();
                                let selected = session.map_mode == mode;
                                let response = ui.add_enabled(
                                    available,
                                    egui::Button::new(
                                        egui::RichText::new(mode.label()).size(14.0).color(
                                            if selected {
                                                theme::background()
                                            } else {
                                                theme::text()
                                            },
                                        ),
                                    )
                                    .fill(if selected {
                                        theme::accent()
                                    } else {
                                        theme::panel_raised()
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
                                if index % 2 == 1 {
                                    ui.end_row();
                                }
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
/// The agreements the player has and the offers waiting on them.
fn diplomacy_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    egui::Panel::left("diplomacy panel")
        .exact_size(MARKET_PANEL_WIDTH)
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(18, 14)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Diplomacy")
                        .size(15.0)
                        .color(theme::text())
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        bar.close();
                    }
                });
            });
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                super::country::inbox(ui, &mut bar.diplomacy, session, actions);
            });
        });
}

fn market_panel(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::left("market panel")
        .exact_size(MARKET_PANEL_WIDTH)
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(18, 14)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Market")
                        .size(15.0)
                        .color(theme::text())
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
                .color(theme::text_dim())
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
                        .color(theme::danger()),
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
                // Grouped by kind, in the order the kinds first appear: the goods that expanded goods adds
                // come after the rest of the catalogue and belong beside the ones they came from.
                let mut kinds: Vec<&str> = Vec::new();
                for good in catalogue.goods() {
                    if !kinds.contains(&good.category.as_str()) {
                        kinds.push(&good.category);
                    }
                }
                let mut shown: Vec<&moc_core::Good> = catalogue.goods().iter().collect();
                shown.sort_by_key(|good| {
                    kinds
                        .iter()
                        .position(|kind| *kind == good.category)
                        .unwrap_or(usize::MAX)
                });
                for good in shown {
                    // Education and the ways of making electricity are not sold: they
                    // name what a school or a power plant is set to. A good that was split
                    // into others (meat, when there is beef and pork) is not sold either.
                    if !good.is_traded() || catalogue.is_hidden(good.id) {
                        continue;
                    }
                    if good.category != category {
                        category = &good.category;
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(category.replace('_', " ").to_uppercase())
                                .size(11.0)
                                .color(theme::accent())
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
        ("Fed".to_owned(), theme::accent())
    } else {
        (
            format!("{:.0}% of people go hungry", hunger * 100.0),
            theme::danger(),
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
                .color(theme::danger()),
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
            .color(theme::text_dim()),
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
            .color(theme::text_dim()),
    );
    for class in classes {
        let share = if people == 0 {
            0.0
        } else {
            class.headcount as f64 / people as f64 * 100.0
        };
        let hungry = class.nutrition.hungry();
        let colour = if hungry >= 0.02 {
            theme::danger()
        } else {
            theme::text()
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
                .color(theme::text()),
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
                        theme::text_dim()
                    } else if quote.price > moc_core::market::EQUILIBRIUM_PRICE * 1.25 {
                        theme::danger()
                    } else if quote.price < moc_core::market::EQUILIBRIUM_PRICE * 0.8 {
                        theme::accent()
                    } else {
                        theme::text()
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
                    let label = ui.label(
                        egui::RichText::new(flow)
                            .size(11.0)
                            .color(theme::text_dim()),
                    );
                    // What it was made from, where that is more than one thing: the pork and the
                    // beef in the meat, which sell at one price.
                    let made = market.sources_of(good.id);
                    if made.len() > 1 || quote.unsold > 0.0 {
                        label.on_hover_text(source_note(catalogue, &made, &quote));
                    }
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
                    ui.label(
                        egui::RichText::new(note)
                            .size(11.0)
                            .color(theme::text_dim()),
                    );
                }
            }
        });
    });
}

/// What a good was made from last week, for a tooltip: each source and how much it made, and how much
/// was left over because some of the buyers would not take it.
fn source_note(
    catalogue: &moc_core::Catalogue,
    made: &[(moc_core::GoodId, f32)],
    quote: &moc_core::market::Quote,
) -> String {
    let mut lines = vec![format!("Made {:.1}, from:", quote.supply)];
    for (source, amount) in made {
        let name = catalogue
            .get(*source)
            .map_or("something", |good| good.name.as_str());
        lines.push(format!("  {name}: {amount:.1}"));
    }
    if quote.unsold > 0.0 {
        lines.push(format!(
            "{:.1} could not be sold: some buyers will not take some of what it is made from.",
            quote.unsold
        ));
    }
    lines.join("\n")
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

/// The country's population: how many, how fast they are growing, births against deaths, and where
/// the growth comes from.
fn population_panel(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::bottom("population panel")
        .exact_size(POPULATION_PANEL_HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(20, 14)),
        )
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                if ui.button("Close").clicked() {
                    bar.close();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                    ui.vertical(|ui| match session.country_growth() {
                        Some((name, change)) => {
                            super::demography::country_panel_contents(
                                ui,
                                &name,
                                &change,
                                session.country_vitals().as_ref(),
                            );
                        }
                        None => {
                            ui.label(
                                egui::RichText::new("Population")
                                    .size(15.0)
                                    .color(theme::text())
                                    .strong(),
                            );
                            ui.add_space(8.0);
                            super::widgets::caption(
                                ui,
                                "An observer game has no country of its own: pick a province to see its people.",
                            );
                        }
                    });
                });
            });
        });
}

/// A panel that is only a label so far.
///
/// Shown rather than left out so the bar's proportions can be judged with all
/// five controls doing something, and so it is obvious which are still empty.
fn placeholder_panel(ui: &mut egui::Ui, bar: &mut CommandBar, panel: Panel) {
    let (title, blurb) = match panel {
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
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(20, 14)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .size(15.0)
                        .color(theme::text())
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
                    .color(theme::text_dim())
                    .italics(),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("Not built yet.")
                    .size(13.0)
                    .color(theme::accent()),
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
        bar.toggle(Panel::Budget);
        assert_eq!(bar.open, Panel::Budget);
        bar.toggle(Panel::Budget);
        assert_eq!(bar.open, Panel::None);
    }

    #[test]
    fn opening_a_second_panel_replaces_the_first() {
        // Only one can be open: they all occupy the same strip above the bar,
        // so two at once would stack and push the bar off the screen.
        let mut bar = CommandBar::default();
        bar.toggle(Panel::Budget);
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
