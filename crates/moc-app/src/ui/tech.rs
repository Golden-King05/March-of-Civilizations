//! The technology screen.
//!
//! Drawn as a full-window panel over the map rather than as a separate screen,
//! so the campaign stays live behind it and the clock keeps running while it is
//! open — a player should be able to watch research land.
//!
//! The tree is laid out by era down the page and coloured by whether the
//! player's nation holds each technology, because the two questions this screen
//! exists to answer are "how far along am I" and "what can I take next".

use moc_core::tr;
use moc_core::{Era, GameState, Research, TechCategory, TechId, TechTree, Technology};

use super::{Action, theme};
use crate::session::GameSession;

/// Fill for a technology the nation already holds.
///
/// Lighter than a plain raised panel, which was the first choice and turned out to be indistinguishable
/// from an ordinary chip at a glance.
fn held_fill() -> egui::Color32 {
    theme::panel_raised().lerp_to_gamma(theme::accent(), 0.22)
}

/// Transient state of the technology screen.
#[derive(Debug)]
pub struct TechScreen {
    pub open: bool,
    /// Category filter; `None` shows all four.
    pub category: Option<TechCategory>,
    /// Era the player has scrolled to, remembered between openings.
    pub era: Era,
    /// Technology whose detail is shown, if any.
    pub selected: Option<TechId>,
}

impl Default for TechScreen {
    fn default() -> Self {
        Self {
            open: false,
            category: None,
            era: Era::IndustrialDawn,
            selected: None,
        }
    }
}

impl TechScreen {
    /// Opens on the era the campaign's own date falls in, which is almost
    /// always the one the player wants to look at first.
    pub fn open_for(&mut self, state: &GameState) {
        self.open = true;
        self.era = Era::of_year(state.date.year());
    }
}

/// Draws the screen if it is open.
///
/// A central panel rather than a floating window: it takes exactly the space
/// the top bar and any sidebar have left, so it can never be sized off the
/// edge of a small window or need scrolling to reach its own close button.
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    screen: &mut TechScreen,
    actions: &mut Vec<Action>,
) {
    if !screen.open {
        return;
    }

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .inner_margin(egui::Margin::same(16))
                .stroke(egui::Stroke::new(1.0, theme::border())),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("tech.draw.technology"))
                        .font(theme::display(28.0))
                        .color(theme::text()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_sized([64.0, 26.0], egui::Button::new(tr!("tech.draw.close")))
                        .on_hover_text(tr!("tech.draw.close_technology_screen_t"))
                        .clicked()
                    {
                        screen.open = false;
                    }
                });
            });
            ui.add_space(6.0);
            body(ui, session, screen);
        });

    // Nothing on this screen changes the game yet; the parameter is here so
    // that selecting a research target has somewhere to go when it does.
    let _ = actions;
}

fn body(ui: &mut egui::Ui, session: &GameSession, screen: &mut TechScreen) {
    let tree = &*session.tech;
    if tree.is_empty() {
        ui.label(
            egui::RichText::new(tr!("tech.body.no_technology_tree_loaded_check"))
                .color(theme::text_dim())
                .italics(),
        );
        return;
    }

    let held = session
        .state
        .player_country()
        .map(|country| country.technologies.clone())
        .unwrap_or_default();
    let research = session
        .state
        .player_country()
        .and_then(|country| country.research.clone());

    summary(ui, session, tree, held.len(), research.as_ref());
    ui.add_space(8.0);
    filters(ui, screen);
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);

    // The grid on the left, the detail of whatever is selected on the right.
    ui.horizontal_top(|ui| {
        let detail_width = 300.0;
        let grid_width = (ui.available_width() - detail_width - 16.0).max(240.0);

        ui.allocate_ui(egui::vec2(grid_width, ui.available_height()), |ui| {
            // Explicitly vertical: this `Ui` is a child of a horizontal one, and
            // would otherwise lay its rows out side by side.
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        grid(ui, tree, screen, &held, research.as_ref());
                    });
            });
        });

        ui.separator();
        ui.allocate_ui(egui::vec2(detail_width, ui.available_height()), |ui| {
            ui.vertical(|ui| detail(ui, tree, screen, &held));
        });
    });
}

/// The player's position on the tree, in one line, plus what they are on now.
fn summary(
    ui: &mut egui::Ui,
    session: &GameSession,
    tree: &TechTree,
    held: usize,
    research: Option<&Research>,
) {
    let nation = session
        .state
        .player_country()
        .map(|country| country.name.clone())
        .unwrap_or_else(|| tr!("tech.summary.observer"));

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(nation).size(20.0).strong());
        ui.label(
            egui::RichText::new(tr!(
                "tech.summary.held_tree_technologies",
                held = held,
                tree = tree.len()
            ))
            .size(14.0)
            .color(theme::text_dim()),
        );
    });

    match research {
        Some(research) => {
            let name = tree
                .get(research.tech)
                .map(|t| t.name.as_str())
                .map_or_else(|| tr!("tech.something"), str::to_owned);
            ui.add(
                egui::ProgressBar::new(research.fraction())
                    .desired_height(18.0)
                    .fill(theme::accent().gamma_multiply(0.6))
                    .text(
                        egui::RichText::new(tr!(
                            "tech.summary.researching_name_days_remaining_days",
                            name = name,
                            days_remaining = research.days_remaining()
                        ))
                        .size(13.0),
                    ),
            );
        }
        None if session.state.player_country().is_some() => {
            ui.label(
                egui::RichText::new(tr!("tech.summary.nothing_left_research"))
                    .size(13.0)
                    .color(theme::text_dim())
                    .italics(),
            );
        }
        None => {
            ui.label(
                egui::RichText::new(tr!("tech.summary.observing_pick_nation_have_tree"))
                    .size(13.0)
                    .color(theme::text_dim())
                    .italics(),
            );
        }
    }
}

fn filters(ui: &mut egui::Ui, screen: &mut TechScreen) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(tr!("tech.filters.era"))
                .size(13.0)
                .color(theme::text_dim()),
        );
        for era in Era::ALL {
            let (first, last) = era.years();
            if ui
                .add(egui::Button::selectable(screen.era == era, era.name()))
                .on_hover_text(format!("{first}-{last}"))
                .clicked()
            {
                screen.era = era;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(tr!("tech.filters.field"))
                .size(13.0)
                .color(theme::text_dim()),
        );
        if ui
            .add(egui::Button::selectable(
                screen.category.is_none(),
                &tr!("tech.filters.all"),
            ))
            .clicked()
        {
            screen.category = None;
        }
        for category in TechCategory::ALL {
            if ui
                .add(egui::Button::selectable(
                    screen.category == Some(category),
                    category.name(),
                ))
                .clicked()
            {
                screen.category = Some(category);
            }
        }
    });
}

/// One era's technologies, grouped by field.
fn grid(
    ui: &mut egui::Ui,
    tree: &TechTree,
    screen: &mut TechScreen,
    held: &moc_core::TechSet,
    research: Option<&Research>,
) {
    let (first, last) = screen.era.years();
    ui.label(
        egui::RichText::new(tr!(
            "tech.grid.era_first_last",
            era = screen.era.name(),
            value1 = first,
            value2 = last
        ))
        .size(17.0)
        .color(theme::accent())
        .strong(),
    );
    ui.add_space(6.0);

    let ids = tree.in_era(screen.era);
    let mut drawn = 0usize;

    for category in TechCategory::ALL {
        if screen.category.is_some_and(|only| only != category) {
            continue;
        }
        let of_category: Vec<TechId> = ids
            .iter()
            .copied()
            .filter(|&id| tree.get(id).is_some_and(|t| t.category == category))
            .collect();
        if of_category.is_empty() {
            continue;
        }

        let have = of_category.iter().filter(|&&id| held.contains(id)).count();
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr!(
                "tech.grid.category_have_category",
                category = category.name(),
                value1 = have,
                value2 = of_category.len()
            ))
            .size(14.0)
            .color(theme::text_dim()),
        );

        ui.horizontal_wrapped(|ui| {
            for id in of_category {
                let Some(technology) = tree.get(id) else {
                    continue;
                };
                let researching = research.is_some_and(|r| r.tech == id);
                if chip(
                    ui,
                    technology,
                    held,
                    tree,
                    researching,
                    screen.selected == Some(id),
                ) {
                    screen.selected = Some(id);
                }
                drawn += 1;
            }
        });
    }

    if drawn == 0 {
        ui.label(
            egui::RichText::new(tr!("tech.grid.nothing_this_era_that_field"))
                .size(13.0)
                .color(theme::text_dim())
                .italics(),
        );
    }
}

/// One technology, coloured by whether it is held, open, or still blocked.
fn chip(
    ui: &mut egui::Ui,
    technology: &Technology,
    held: &moc_core::TechSet,
    tree: &TechTree,
    researching: bool,
    selected: bool,
) -> bool {
    let researched = held.contains(technology.id);
    let available = !researched && tree.prerequisites_met(technology.id, held);

    // Four states that have to be told apart at a glance, so each differs in
    // more than one way. Fill alone was too subtle to scan: held technologies
    // also carry a tick, which is the only marker that survives being looked at
    // quickly.
    let (text_colour, background) = if researched {
        (theme::text(), held_fill())
    } else if researching {
        (theme::background(), theme::accent())
    } else if available {
        (theme::text(), theme::background())
    } else {
        (theme::text_dim(), theme::background())
    };

    let label = egui::RichText::new(if researched {
        format!("✔ {}", technology.name)
    } else {
        technology.name.clone()
    })
    .size(13.0)
    .color(text_colour);
    let button = egui::Button::new(label)
        .fill(background)
        .stroke(egui::Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                theme::accent()
            } else {
                theme::border()
            },
        ))
        .min_size(egui::vec2(150.0, 26.0));

    let response = ui.add(button).on_hover_text(hover(technology, tree, held));
    response.clicked()
}

fn hover(technology: &Technology, tree: &TechTree, held: &moc_core::TechSet) -> String {
    let mut text = tr!(
        "tech.hover.technology_category_year_months_months",
        technology = technology.name,
        category = technology.category.name(),
        year = technology.year,
        months = technology.months,
        description = technology.description
    );
    if !technology.requires.is_empty() {
        text.push_str("\n\nRequires:");
        for &prerequisite in &technology.requires {
            let Some(needed) = tree.get(prerequisite) else {
                continue;
            };
            let mark = if held.contains(prerequisite) {
                "✔"
            } else {
                "·"
            };
            text.push_str(&tr!(
                "tech.hover.mark_needed",
                value1 = mark,
                needed = needed.name
            ));
        }
    }
    text
}

/// The selected technology in full, or a prompt when nothing is selected.
fn detail(ui: &mut egui::Ui, tree: &TechTree, screen: &TechScreen, held: &moc_core::TechSet) {
    let Some(technology) = screen.selected.and_then(|id| tree.get(id)) else {
        ui.label(
            egui::RichText::new(tr!("tech.detail.select_technology_read_about_it"))
                .size(13.0)
                .color(theme::text_dim())
                .italics(),
        );
        return;
    };

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(&technology.name)
                    .size(19.0)
                    .color(theme::text())
                    .strong(),
            );
            ui.label(
                egui::RichText::new(tr!(
                    "tech.detail.category_year_months_months",
                    category = technology.category.name(),
                    year = technology.year,
                    months = technology.months
                ))
                .size(12.0)
                .color(theme::text_dim()),
            );
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&technology.description).size(14.0));
            ui.add_space(10.0);

            let status = if held.contains(technology.id) {
                tr!("tech.detail.researched")
            } else if tree.prerequisites_met(technology.id, held) {
                tr!("tech.detail.available")
            } else {
                tr!("tech.detail.prerequisites_not_met")
            };
            ui.label(
                egui::RichText::new(status)
                    .size(13.0)
                    .color(theme::accent())
                    .strong(),
            );

            if !technology.requires.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(tr!("tech.detail.requires"))
                        .size(13.0)
                        .color(theme::text_dim()),
                );
                for &prerequisite in &technology.requires {
                    let Some(needed) = tree.get(prerequisite) else {
                        continue;
                    };
                    let done = held.contains(prerequisite);
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {}",
                            if done { "✔" } else { "·" },
                            needed.name
                        ))
                        .size(13.0)
                        .color(if done {
                            theme::text()
                        } else {
                            theme::text_dim()
                        }),
                    );
                }
            }

            // What this unlocks is as useful as what it needs, and it is the
            // only view of the tree that reads downward rather than upward.
            let unlocks: Vec<&Technology> = tree
                .technologies()
                .iter()
                .filter(|other| other.requires.contains(&technology.id))
                .collect();
            if !unlocks.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(tr!("tech.detail.leads"))
                        .size(13.0)
                        .color(theme::text_dim()),
                );
                for other in unlocks {
                    ui.label(
                        egui::RichText::new(format!("· {} ({})", other.name, other.year))
                            .size(13.0)
                            .color(theme::text_dim()),
                    );
                }
            }
        });
}
