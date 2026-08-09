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
//! Map modes are the exception: a short column above the circle, since the
//! choice is one click and belongs next to the control that opened it. Building
//! takes the full width, because it is a working panel rather than a menu — it
//! has to show every kind of building, what room is left, and eventually what
//! each one costs.

use moc_core::Building;

use super::{Action, theme};
use crate::session::{GameSession, MapMode};

/// How far the row of controls floats above the bottom of the screen.
const BAR_MARGIN: f32 = 10.0;
/// Height of the row of controls, for placing anything above it.
const BAR_HEIGHT: f32 = 46.0;
/// Diameter of the map-mode button. Larger than the bar is tall, which is what
/// makes it sit proud of it.
const CIRCLE_DIAMETER: f32 = 76.0;
const BUTTON_WIDTH: f32 = 132.0;
/// Heights of the panels that open along the bottom. The floating row is
/// lifted clear of whichever is showing.
const BUILDING_PANEL_HEIGHT: f32 = 210.0;
const PLACEHOLDER_PANEL_HEIGHT: f32 = 120.0;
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
    /// How far the floating controls must sit above the bottom of the screen to
    /// clear whatever panel is open. Nothing open means the row floats over the
    /// map with only its own margin beneath it.
    fn lift(&self) -> f32 {
        BAR_MARGIN
            + match self.open {
                Panel::Building => BUILDING_PANEL_HEIGHT,
                Panel::Population | Panel::Budget | Panel::Production => PLACEHOLDER_PANEL_HEIGHT,
                Panel::MapModes | Panel::None => 0.0,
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
    match bar.open {
        Panel::Building => building_panel(ui, session, bar),
        // Map modes float above the circle rather than stacking, so they are
        // drawn with the circle itself.
        Panel::MapModes | Panel::None => {}
        other => placeholder_panel(ui, bar, other),
    }

    // After the panel, so the row can be lifted clear of it, and so both paint
    // over anything below.
    bar_row(ui, bar);
    map_mode_button(ui, session, bar);
    if bar.open == Panel::MapModes {
        map_mode_panel(ui, session, bar, actions);
    }
}

/// The four square controls, floating along the bottom of the screen.
fn bar_row(ui: &mut egui::Ui, bar: &mut CommandBar) {
    // Floating, so there is no permanent strip across the bottom of the map.
    egui::Area::new(egui::Id::new("command bar"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -bar.lift()))
        .movable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            ui.horizontal(|ui| {
                slot(ui, bar, Panel::Population, "Population");
                slot(ui, bar, Panel::Budget, "Budget");
                // A gap where the circle lands. It is drawn separately so it
                // can stand taller than the row without stretching it.
                ui.add_space(CIRCLE_DIAMETER);
                slot(ui, bar, Panel::Production, "Production");
                slot(ui, bar, Panel::Building, "Building");
            });
        });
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
    // Four pixels lower than the row, so the circle reads as seated on it
    // rather than beside it.
    let seat = bar.lift() - 4.0;

    let response = egui::Area::new(egui::Id::new("map mode button"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -seat))
        .movable(false)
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
    // Clear of the circle, which itself stands clear of the row.
    let lift = bar.lift() + BAR_HEIGHT + 34.0;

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
fn building_panel(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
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
