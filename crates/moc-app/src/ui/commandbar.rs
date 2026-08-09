//! The command bar along the bottom of the screen.
//!
//! Five controls: four square panels and a round one in the middle, which sits
//! proud of the bar and is deliberately the largest thing on it because map
//! modes are what a player reaches for most.
//!
//! ```text
//!     [ Population ] [ Budget ]  ( ◯ )  [ Production ] [ Building ]
//!                              map modes
//! ```
//!
//! Panels open upward out of the bar rather than covering the screen. Map modes
//! open a short list directly above the circle, since the choice is a single
//! click and wants to be near the control that opened it. Building opens the
//! full width of the screen, because it is a working panel rather than a menu:
//! it has to show every kind of building, what room is left for it, and — once
//! there is an economy to pay for them — what each one costs.

use moc_core::Building;

use super::{Action, theme};
use crate::session::{GameSession, MapMode};

/// Height of the bar itself, not counting anything opened above it.
const BAR_HEIGHT: f32 = 56.0;
/// Diameter of the map-mode button. Larger than the bar is tall, which is what
/// makes it sit proud of it.
const CIRCLE_DIAMETER: f32 = 76.0;
const BUTTON_WIDTH: f32 = 132.0;
const BUTTON_HEIGHT: f32 = 38.0;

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
}

/// The bar's own state: nothing but what it has open.
#[derive(Debug, Clone, Default)]
pub struct CommandBar {
    pub open: Panel,
}

impl CommandBar {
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
    egui::Panel::bottom("command bar")
        .exact_size(BAR_HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                // Centring by hand rather than with a layout: the circle has to
                // land on the middle of the screen exactly, and everything else
                // is placed relative to it.
                let full = ui.available_width();
                let sides = BUTTON_WIDTH * 2.0 + ui.spacing().item_spacing.x * 2.0;
                let margin = ((full - sides * 2.0 - CIRCLE_DIAMETER) * 0.5).max(0.0);

                ui.add_space(margin);
                slot(ui, bar, Panel::Population, "Population");
                slot(ui, bar, Panel::Budget, "Budget");
                // A gap rather than the control itself: the circle is drawn as
                // a floating area so it can overflow the bar upward, which a
                // widget inside the panel would simply be clipped to.
                ui.add_space(CIRCLE_DIAMETER);
                slot(ui, bar, Panel::Production, "Production");
                slot(ui, bar, Panel::Building, "Building");
            });
        });

    // The bar is added first, so it takes the very bottom of the screen and
    // anything opened afterwards stacks above it rather than under it.
    match bar.open {
        Panel::Building => building_panel(ui, session, bar),
        // Map modes float above the circle rather than stacking, so they are
        // drawn with the circle itself.
        Panel::MapModes | Panel::None => {}
        other => placeholder_panel(ui, bar, other),
    }

    // Last, so both paint over the bar.
    map_mode_button(ui, session, bar);
    if bar.open == Panel::MapModes {
        map_mode_panel(ui, session, bar, actions);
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

/// The round map-mode control in the middle.
///
/// A floating area rather than a widget in the bar, because it is taller than
/// the bar is and has to overflow it upward — that overhang is the whole
/// silhouette. Anchored to the bottom centre of the screen so it lands on the
/// gap the bar leaves for it however wide the window gets.
fn map_mode_button(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    /// How far the circle's bottom sits above the bottom of the screen.
    const SEAT: f32 = 6.0;

    let response = egui::Area::new(egui::Id::new("map mode button"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -SEAT))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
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
            response
        })
        .inner;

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
    /// Clear of the circle, which itself stands clear of the bar.
    const LIFT: f32 = BAR_HEIGHT + 34.0;

    egui::Area::new(egui::Id::new("map mode list"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -LIFT))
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
fn building_panel(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::bottom("building panel")
        .exact_size(210.0)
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
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        bar.close();
                    }
                });
            });
            ui.add_space(10.0);

            let Some(details) = details else {
                ui.label(
                    egui::RichText::new(
                        "Select a province. Buildings are built against the pool its \
                         state's owner has there.",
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

                    for building in Building::ALL {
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
                            // Mines and quarries are limited by what is under
                            // the province rather than by a pool.
                            _ => {
                                let deposits = industry.deposits.len();
                                (
                                    0,
                                    if deposits == 0 {
                                        "nothing to extract here".to_owned()
                                    } else {
                                        format!("{deposits} deposits here")
                                    },
                                )
                            }
                        };
                        building_card(ui, building, standing, room, &note);
                    }
                });
            });
        });
}

/// One building's card in the panel.
fn building_card(ui: &mut egui::Ui, building: Building, standing: u32, room: u32, note: &str) {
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
                    egui::RichText::new(if room > 0 {
                        format!("room for {room} more")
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
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(note)
                        .size(12.0)
                        .color(theme::TEXT_DIM)
                        .italics(),
                );
            });
        });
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
        .exact_size(120.0)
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
