//! The controls over the map: a rail of icons down the left edge, and a switcher for the map's mode.
//!
//! ```text
//!   ┌──────┐
//!   │ Country   │                        ( Terrain  ⌄ )
//!   │ People    │
//!   │ Market    │                    the map-mode switcher
//!   │ Trade     │                    floats at the foot of the map
//!   │ Diplomacy │
//!   │ Tech      │
//!   │ Build     │
//!   └──────┘
//! ```
//!
//! Everything a player asks about their own country is one button on the rail, with its name under it, so
//! none of it has to be remembered or hunted for; what a button opens is a real panel beside the rail. The
//! switcher is the only thing that floats. Map modes are about what the map shows, not about the country, and
//! one click on the pill shows them all.
//!
//! What opens *is* a real panel, and deliberately so. A floating area is laid out unbounded in egui, which makes
//! it claim a rectangle far larger than it draws — large enough to swallow clicks meant for the map on the other
//! side of the screen. A panel reports an honest rect, so the map stays clickable everywhere the panel is not.
//! The switcher sits in the middle of the map that the panels leave free.

use super::icons::{self, Icon};
use super::{Action, kit, theme};
use crate::session::{GameSession, MapMode};
use moc_core::tr;

/// How far the map-mode switcher floats above the bottom of the screen, or of the panel there.
const BAR_MARGIN: f32 = 14.0;
/// The Population panel has figures and bars to fit.
const POPULATION_PANEL_HEIGHT: f32 = 190.0;
pub(super) const MARKET_PANEL_WIDTH: f32 = 460.0;
/// The rail down the left edge.
pub(super) const RAIL_WIDTH: f32 = 78.0;
/// A map mode's button in the switcher's list.
const MODE_BUTTON_WIDTH: f32 = 150.0;
const PILL_HEIGHT: f32 = 38.0;

/// Which panel the bar currently has open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    MapModes,
    Population,
    /// The player's own country.
    Country,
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
    /// What the Diplomacy and Country panels remember: the tab and the counter-offers being typed.
    pub diplomacy: super::country::CountryPanel,
    /// What the Economy panel remembers: its tab, search and filter.
    pub economy: super::economy::EconomyState,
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

/// Draws the rail, the switcher, and whatever the bar has open.
///
/// `buildings_active` is whether the province panel is showing its Buildings tab, which is
/// what the Building button opens; `tech_open` whether the technology screen is up.
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    tech_open: bool,
    buildings_active: bool,
    actions: &mut Vec<Action>,
) {
    // The rail goes in first so it takes the full height of the window and runs up to the top bar; panels
    // that open beside it follow, and the bottom ones sit across the foot of what is left.
    rail(ui, session, bar, tech_open, buildings_active, actions);
    match bar.open {
        Panel::Market => super::economy::panel(ui, session, bar, actions),
        Panel::Trade => super::trade::panel(ui, session, bar, actions),
        Panel::Diplomacy => diplomacy_panel(ui, session, bar, actions),
        Panel::Country => own_country_panel(ui, session, bar, actions),
        Panel::Population => population_panel(ui, session, bar),
        // The mode list opens above the switcher rather than stacking below.
        Panel::MapModes | Panel::None => {}
    }
}

/// What floats over the map: the switcher and the key to the map's colours. Drawn once every panel is in, so
/// that they sit in the middle of the map that is left rather than the middle of the window.
pub fn floating(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    tech_open: bool,
    actions: &mut Vec<Action>,
) {
    // The technology screen covers the whole map.
    if tech_open {
        return;
    }
    let free = ui.available_rect_before_wrap();
    map_switcher(ui, session, bar, free);
    if bar.open == Panel::MapModes {
        map_mode_panel(ui, session, bar, free, actions);
    }
    schooling_legend(ui, session, free);
    flow_legend(ui, session, free);
}

/// The key to the schooling maps: the shade from the fewest to the most, and the shares they
/// stand for. Down in the right-hand corner, clear of the map mode list and the switcher.
fn schooling_legend(ui: &mut egui::Ui, session: &GameSession, free: egui::Rect) {
    let Some((level, low, high)) = session.schooling_legend() else {
        return;
    };
    egui::Area::new(egui::Id::new("schooling legend"))
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(free.right_bottom() - egui::vec2(14.0, BAR_MARGIN))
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
                        egui::RichText::new(tr!(
                            "commandbar.schooling_legend.level_share_people",
                            level = level.name()
                        ))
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
                            theme::adapt(egui::Color32::from_rgb(
                                colour.0[0],
                                colour.0[1],
                                colour.0[2],
                            )),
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
fn flow_legend(ui: &mut egui::Ui, session: &GameSession, free: egui::Rect) {
    let mode = session.map_mode;
    if !mode.is_flow() {
        return;
    }
    let scale = mode.flow_scale();
    let signed = mode.flow_is_signed();
    let (title, low, middle, high) = match mode {
        MapMode::Migration => (
            tr!("commandbar.flow_legend.migration_people_year_per_1"),
            tr!("commandbar.flow_legend.leaving"),
            tr!("commandbar.flow_legend.level"),
            tr!("commandbar.flow_legend.arriving"),
        ),
        MapMode::BirthRate => (
            tr!("commandbar.flow_legend.births_year_per_1_000"),
            tr!("commandbar.flow_legend.few"),
            String::new(),
            tr!("commandbar.flow_legend.many"),
        ),
        MapMode::DeathRate => (
            tr!("commandbar.flow_legend.deaths_year_per_1_000"),
            tr!("commandbar.flow_legend.few"),
            String::new(),
            tr!("commandbar.flow_legend.many"),
        ),
        _ => (
            tr!("commandbar.flow_legend.growth_people_year_per_1"),
            tr!("commandbar.flow_legend.shrinking"),
            tr!("commandbar.flow_legend.level"),
            tr!("commandbar.flow_legend.growing"),
        ),
    };
    egui::Area::new(egui::Id::new("flow legend"))
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(free.right_bottom() - egui::vec2(14.0, BAR_MARGIN))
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
                            theme::adapt(egui::Color32::from_rgb(
                                colour.0[0],
                                colour.0[1],
                                colour.0[2],
                            )),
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

/// The rail: one button for each thing a player asks about their country, in the order they are asked.
///
/// A panel, not a floating area, for the reason in the module's head: a panel is what makes the buttons take
/// their own clicks instead of letting them through to the map.
fn rail(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    tech_open: bool,
    buildings_active: bool,
    actions: &mut Vec<Action>,
) {
    let has_country = session.state.player.is_some();
    let has_selection = session.selected_province().is_some();
    let waiting = session.offers_waiting();
    egui::Panel::left("rail")
        .exact_size(RAIL_WIDTH)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .inner_margin(egui::Margin::symmetric(6, 8)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if kit::rail_button(
                ui,
                Icon::Country,
                &tr!("commandbar.rail.country"),
                bar.open == Panel::Country,
                has_country,
                0,
                &if has_country {
                    tr!("commandbar.rail.your_country")
                } else {
                    tr!("commandbar.rail.take_country_first")
                },
            )
            .clicked()
            {
                bar.toggle(Panel::Country);
            }
            if kit::rail_button(
                ui,
                Icon::Population,
                &tr!("commandbar.rail.people"),
                bar.open == Panel::Population,
                true,
                0,
                &tr!("commandbar.rail.population_growth_births_deaths"),
            )
            .clicked()
            {
                bar.toggle(Panel::Population);
            }
            kit::rail_divider(ui);
            if kit::rail_button(
                ui,
                Icon::Economy,
                &tr!("commandbar.rail.market"),
                bar.open == Panel::Market,
                true,
                0,
                &tr!("commandbar.rail.market_supply_demand_prices"),
            )
            .clicked()
            {
                bar.toggle(Panel::Market);
            }
            if kit::rail_button(
                ui,
                Icon::Trade,
                &tr!("commandbar.rail.trade"),
                bar.open == Panel::Trade,
                true,
                0,
                &tr!("commandbar.rail.imports_exports_tariffs"),
            )
            .clicked()
            {
                bar.toggle(Panel::Trade);
            }
            if kit::rail_button(
                ui,
                Icon::Diplomacy,
                &tr!("commandbar.rail.diplomacy"),
                bar.open == Panel::Diplomacy,
                true,
                waiting,
                &if waiting > 0 {
                    tr!("commandbar.rail.agreements_embargoes_offers_waiting_answer")
                } else {
                    tr!("commandbar.rail.agreements_embargoes")
                },
            )
            .clicked()
            {
                bar.toggle(Panel::Diplomacy);
            }
            kit::rail_divider(ui);
            if kit::rail_button(
                ui,
                Icon::Building,
                &tr!("commandbar.rail.build"),
                buildings_active,
                has_selection,
                0,
                &if has_selection {
                    tr!("commandbar.rail.build_selected_province")
                } else {
                    tr!("commandbar.rail.select_province_build")
                },
            )
            .clicked()
            {
                actions.push(Action::ShowSidebarTab(super::hud::SidebarTab::Buildings));
            }
            if kit::rail_button(
                ui,
                Icon::Tech,
                &tr!("commandbar.rail.tech"),
                tech_open,
                true,
                0,
                &tr!("commandbar.rail.technology_t"),
            )
            .clicked()
            {
                actions.push(Action::ToggleTechScreen);
            }
        });
}

/// The pill at the foot of the map that names the map's mode, and opens the list of them.
fn map_switcher(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar, free: egui::Rect) {
    let open = bar.open == Panel::MapModes;
    let label = session.map_mode.label();
    egui::Area::new(egui::Id::new("map switcher"))
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(egui::pos2(free.center().x, free.bottom() - BAR_MARGIN))
        .movable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            let font = theme::strong(14.0);
            let galley = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font, theme::text());
            let size = egui::vec2(galley.size().x + 74.0, PILL_HEIGHT);
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let hovered = response.hovered();
            let painter = ui.painter();
            painter.rect(
                rect,
                egui::CornerRadius::same((PILL_HEIGHT / 2.0) as u8),
                if open || hovered {
                    theme::panel_raised()
                } else {
                    theme::panel()
                },
                egui::Stroke::new(
                    1.0,
                    if open {
                        theme::accent()
                    } else {
                        theme::border_strong()
                    },
                ),
                egui::StrokeKind::Inside,
            );
            icons::paint(
                painter,
                egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 24.0, rect.center().y),
                    egui::vec2(18.0, 18.0),
                ),
                Icon::Terrain,
                theme::accent(),
            );
            painter.galley(
                egui::pos2(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0),
                galley,
                theme::text(),
            );
            icons::paint(
                painter,
                egui::Rect::from_center_size(
                    egui::pos2(rect.right() - 18.0, rect.center().y),
                    egui::vec2(12.0, 12.0),
                ),
                if open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                },
                theme::text_dim(),
            );
            if response
                .on_hover_text(tr!("commandbar.map_switcher.change_what_map_shows"))
                .clicked()
            {
                bar.toggle(Panel::MapModes);
            }
        });
}

/// The map-mode list, opening upward out of the pill.
///
/// A floating block above the pill: the choice is one click and belongs next to the control that opened it.
fn map_mode_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    free: egui::Rect,
    actions: &mut Vec<Action>,
) {
    // The hierarchy modes need the province layer; without it they would show
    // an empty overlay, so they are disabled rather than silently doing
    // nothing.
    let has_provinces = session.world.provinces.is_some();

    egui::Area::new(egui::Id::new("map mode list"))
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(egui::pos2(
            free.center().x,
            free.bottom() - BAR_MARGIN - PILL_HEIGHT - 8.0,
        ))
        .movable(false)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            kit::framed(ui, |ui| {
                ui.label(
                    egui::RichText::new(tr!("commandbar.map_mode_panel.map_mode"))
                        .font(theme::display(18.0))
                        .color(theme::text()),
                );
                ui.add_space(4.0);
                // Many modes in columns, so the list stays within the screen.
                egui::Grid::new("map modes")
                    .num_columns(3)
                    .spacing(egui::vec2(6.0, 6.0))
                    .show(ui, |ui| {
                        for (index, mode) in MapMode::ALL.into_iter().enumerate() {
                            let available = has_provinces || !mode.uses_overlay();
                            let selected = session.map_mode == mode;
                            let response = ui.add_enabled(
                                available,
                                egui::Button::new(
                                    egui::RichText::new(mode.label())
                                        .font(theme::strong(14.0))
                                        .color(if selected {
                                            theme::on_accent()
                                        } else {
                                            theme::text()
                                        }),
                                )
                                .fill(if selected {
                                    theme::accent()
                                } else {
                                    theme::panel_sunken()
                                })
                                .min_size(egui::vec2(MODE_BUTTON_WIDTH, 32.0)),
                            );
                            if response.clicked() {
                                actions.push(Action::SetMapMode(mode));
                                bar.close();
                            }
                            if !available {
                                response.on_hover_text(tr!(
                                    "commandbar.map_mode_panel.no_province_map_loaded"
                                ));
                            }
                            if index % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
            });
        });
}

/// The player's own country, in the panel a foreign one opens in.
fn own_country_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    let Some(player) = session.state.player else {
        return;
    };
    if super::country::panel(
        ui,
        &mut bar.diplomacy,
        session,
        player,
        MARKET_PANEL_WIDTH,
        actions,
    ) {
        bar.close();
    }
}

/// The agreements the player has and the offers waiting on them.
fn diplomacy_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    let mut closed = false;
    egui::Panel::left("diplomacy panel")
        .exact_size(MARKET_PANEL_WIDTH)
        .frame(kit::panel_frame())
        .show(ui, |ui| {
            closed = kit::panel_header(
                ui,
                Some(Icon::Diplomacy),
                &tr!("commandbar.diplomacy_panel.diplomacy"),
                Some(&tr!(
                    "commandbar.diplomacy_panel.agreements_embargoes_offers_waiting_answer"
                )),
            );
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    super::country::inbox(ui, &mut bar.diplomacy, session, actions);
                });
        });
    if closed {
        bar.close();
    }
}

/// The country's population: how many, how fast they are growing, births against deaths, and where
/// the growth comes from.
fn population_panel(ui: &mut egui::Ui, session: &GameSession, bar: &mut CommandBar) {
    egui::Panel::bottom("population panel")
        .exact_size(POPULATION_PANEL_HEIGHT)
        .frame(kit::panel_frame())
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                if kit::button_icon(ui, Icon::Close, &tr!("commandbar.population_panel.close"))
                    .clicked()
                {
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
                                egui::RichText::new(tr!("commandbar.population_panel.population"))
                                    .size(15.0)
                                    .color(theme::text())
                                    .strong(),
                            );
                            ui.add_space(8.0);
                            super::widgets::caption(
                                ui,
                                &tr!("commandbar.population_panel.observer_game_has_no_country"),
                            );
                        }
                    });
                });
            });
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
        bar.toggle(Panel::Trade);
        assert_eq!(bar.open, Panel::Trade);
        bar.toggle(Panel::Trade);
        assert_eq!(bar.open, Panel::None);
    }

    #[test]
    fn opening_a_second_panel_replaces_the_first() {
        // Only one can be open: they all occupy the same strip above the bar,
        // so two at once would stack and push the bar off the screen.
        let mut bar = CommandBar::default();
        bar.toggle(Panel::Trade);
        bar.toggle(Panel::MapModes);
        assert_eq!(bar.open, Panel::MapModes);
    }

    #[test]
    fn closing_works_from_any_panel() {
        let mut bar = CommandBar::default();
        bar.toggle(Panel::Diplomacy);
        bar.close();
        assert_eq!(bar.open, Panel::None);
    }
}
