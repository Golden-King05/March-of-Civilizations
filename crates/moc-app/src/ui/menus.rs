//! The out-of-game screens: main menu, new game and load game.

use std::sync::Arc;

use moc_core::{CountryTag, SaveSlot, ScenarioId};

use super::{
    Action, card, format_playtime, format_population, format_timestamp, menu_button, theme,
};
use crate::world::{WorldLoader, WorldMap};

/// Draws the main menu.
pub fn main_menu(ui: &mut egui::Ui, actions: &mut Vec<Action>, has_saves: bool) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::BACKGROUND))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.16);
                ui.label(
                    egui::RichText::new("MARCH OF CIVILIZATIONS")
                        .size(46.0)
                        .color(theme::TEXT)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("A grand strategy of industry, politics and empire")
                        .size(16.0)
                        .color(theme::TEXT_DIM)
                        .italics(),
                );
                ui.add_space(48.0);

                if menu_button(ui, "New Game").clicked() {
                    actions.push(Action::ShowNewGame);
                }

                // Disabled rather than hidden: a missing button reads as a bug,
                // a greyed one explains itself.
                let load = ui.add_enabled_ui(has_saves, |ui| menu_button(ui, "Load Game"));
                if load.inner.clicked() {
                    actions.push(Action::ShowLoadGame);
                }
                if !has_saves {
                    load.response.on_hover_text("No saved campaigns yet");
                }

                if menu_button(ui, "Quit").clicked() {
                    actions.push(Action::Quit);
                }
            });

            // Version in the corner, where a build number belongs.
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    egui::RichText::new(format!("version {}", moc_core::VERSION))
                        .size(12.0)
                        .color(theme::TEXT_DIM),
                );
            });
        });
}

/// Transient state of the new game screen.
#[derive(Debug)]
pub struct NewGameScreen {
    pub scenario: ScenarioId,
    pub player: Option<CountryTag>,
    /// Filter text for the country list.
    pub search: String,
    /// Whether the options popup is open.
    pub options_open: bool,
    /// Let the campaign run past the scenario's own end date.
    pub disable_end_date: bool,
    /// Start Somaliland, Kosovo and Palestine as their own countries rather
    /// than folded into Somalia, Serbia and Israel.
    pub enable_disputed_countries: bool,
}

impl Default for NewGameScreen {
    fn default() -> Self {
        Self {
            scenario: ScenarioId::default(),
            player: None,
            search: String::new(),
            options_open: false,
            disable_end_date: false,
            // On by default: an old feature that already existed on the map
            // and only this new toggle turns off.
            enable_disputed_countries: true,
        }
    }
}

/// Draws the new game screen.
pub fn new_game(
    ui: &mut egui::Ui,
    screen: &mut NewGameScreen,
    loader: &WorldLoader,
    actions: &mut Vec<Action>,
) {
    // The footer is a bottom panel, claimed before the central area, so the
    // scrolling nation list can never grow tall enough to push "Begin Campaign"
    // off the bottom of the window.
    egui::Panel::bottom("new game footer")
        .frame(
            egui::Frame::new()
                .fill(theme::BACKGROUND)
                .inner_margin(egui::Margin::symmetric(28, 14)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_sized([140.0, 40.0], egui::Button::new("Back"))
                    .clicked()
                {
                    actions.push(Action::ShowMainMenu);
                }
                if ui
                    .add_sized([140.0, 40.0], egui::Button::new("Options"))
                    .clicked()
                {
                    screen.options_open = !screen.options_open;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // The world must be tessellated before a campaign can
                    // start, so the button waits on the background load rather
                    // than the player waiting on a frozen window earlier.
                    let ready = loader.ready().is_some();
                    let start = ui.add_enabled(
                        ready,
                        egui::Button::new(egui::RichText::new("Begin Campaign").size(19.0))
                            .min_size(egui::vec2(200.0, 40.0)),
                    );
                    if start.clicked() {
                        actions.push(Action::StartGame {
                            scenario: screen.scenario,
                            player: screen.player,
                            disable_end_date: screen.disable_end_date,
                            enable_disputed_countries: screen.enable_disputed_countries,
                        });
                    }
                    if !ready {
                        start.on_hover_text("Waiting for the world map to finish loading");
                    }
                });
            });
        });

    options_popup(ui.ctx(), screen);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(theme::BACKGROUND)
                .inner_margin(egui::Margin::symmetric(28, 22)),
        )
        .show(ui, |ui| {
            ui.label(egui::RichText::new("New Game").size(34.0).strong());
            ui.add_space(12.0);

            ui.columns(2, |columns| {
                scenario_column(&mut columns[0], screen);
                country_column(&mut columns[1], screen, loader);
            });
        });
}

/// The new game screen's options popup, opened from the footer's "Options"
/// button.
///
/// A floating window rather than a third column: everything in it applies
/// equally regardless of which scenario or nation is picked, so it does not
/// belong to either of the two columns those choices already live in.
fn options_popup(ctx: &egui::Context, screen: &mut NewGameScreen) {
    if !screen.options_open {
        return;
    }

    let mut open = true;
    egui::Window::new("Options")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.checkbox(&mut screen.disable_end_date, "Disable end date");
            ui.label(
                egui::RichText::new(
                    "The campaign keeps running past the scenario's own end date instead \
                     of stopping there.",
                )
                .size(13.0)
                .color(theme::TEXT_DIM),
            );
            ui.add_space(10.0);
            ui.checkbox(
                &mut screen.enable_disputed_countries,
                "Enable disputed countries",
            );
            ui.label(
                egui::RichText::new(
                    "Somaliland, Kosovo and Palestine start as their own countries. Turning \
                     this off folds each into the country that claims it — Somalia, Serbia \
                     and Israel — instead.",
                )
                .size(13.0)
                .color(theme::TEXT_DIM),
            );
            // A player already set to one of the three would otherwise start
            // a campaign as a country that no longer exists.
            if !screen.enable_disputed_countries
                && screen.player.is_some_and(crate::world::is_disputed)
            {
                screen.player = None;
            }
        });
    if !open {
        screen.options_open = false;
    }
}

fn scenario_column(ui: &mut egui::Ui, screen: &mut NewGameScreen) {
    ui.label(
        egui::RichText::new("Starting Date")
            .size(20.0)
            .color(theme::ACCENT),
    );
    ui.add_space(6.0);

    for id in ScenarioId::ALL {
        let selected = screen.scenario == id;
        let definition = id.definition();

        let response = egui::Frame::new()
            .fill(if selected {
                theme::ACCENT.gamma_multiply(0.22)
            } else {
                theme::PANEL_RAISED
            })
            .stroke(egui::Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected {
                    theme::ACCENT
                } else {
                    theme::BORDER
                },
            ))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(definition.title).size(21.0).strong());
                ui.label(
                    egui::RichText::new(definition.summary)
                        .size(14.0)
                        .color(theme::ACCENT),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(definition.description)
                        .size(14.0)
                        .color(theme::TEXT_DIM),
                );
            })
            .response;

        // The whole card is the click target, not just a radio button.
        if response.interact(egui::Sense::click()).clicked() {
            screen.scenario = id;
        }
        ui.add_space(10.0);
    }
}

fn country_column(ui: &mut egui::Ui, screen: &mut NewGameScreen, loader: &WorldLoader) {
    ui.label(
        egui::RichText::new("Nation")
            .size(20.0)
            .color(theme::ACCENT),
    );
    ui.add_space(6.0);

    let Some(world) = loader.ready() else {
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(error) = loader.error() {
                ui.colored_label(theme::DANGER, "The world map could not be loaded.");
                ui.label(egui::RichText::new(error).size(13.0).color(theme::TEXT_DIM));
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Preparing the world…");
                });
            }
        });
        return;
    };

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut screen.search)
                .hint_text("Search nations")
                .desired_width(ui.available_width() - 110.0),
        );
        if ui.button("Observer").clicked() {
            screen.player = None;
        }
    });
    ui.add_space(6.0);

    let selected_label = match screen.player.and_then(|tag| world.countries.get(&tag)) {
        Some(country) => format!("Playing as {} ({})", country.name, country.tag),
        None => "Observing — no nation selected".to_owned(),
    };
    ui.label(egui::RichText::new(selected_label).color(theme::ACCENT));
    ui.add_space(6.0);

    country_list(ui, screen, world);
}

fn country_list(ui: &mut egui::Ui, screen: &mut NewGameScreen, world: &Arc<WorldMap>) {
    let needle = screen.search.trim().to_lowercase();
    let year = screen.scenario.start_date().year();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut shown = 0usize;

            for country in world.playable_countries() {
                if !screen.enable_disputed_countries && crate::world::is_disputed(country.tag) {
                    continue;
                }
                if !needle.is_empty()
                    && !country.name.to_lowercase().contains(&needle)
                    && !country.tag.as_str().to_lowercase().contains(&needle)
                {
                    continue;
                }
                shown += 1;

                let selected = screen.player == Some(country.tag);
                let response = ui.selectable_label(
                    selected,
                    egui::RichText::new(format!("{}  ({})", country.name, country.tag)),
                );
                if response.clicked() {
                    screen.player = Some(country.tag);
                }
                // The scenario's own year, not the present day: picking Prussia
                // in 1836 should not be annotated with Germany's population in
                // 2016.
                let people =
                    world.country_population(year, country.tag, screen.enable_disputed_countries);
                if people > 0 {
                    response.on_hover_text(format!(
                        "Population in {year}: {}",
                        format_population(people)
                    ));
                }
            }

            if shown == 0 {
                ui.label(
                    egui::RichText::new("No nation matches that search.")
                        .color(theme::TEXT_DIM)
                        .italics(),
                );
            }
        });
}

/// Transient state of the load game screen.
#[derive(Debug, Default)]
pub struct LoadGameScreen {
    pub slots: Vec<SaveSlot>,
    /// True when the screen was opened from inside a campaign, so "Back"
    /// returns to that campaign instead of discarding it for the main menu.
    pub from_game: bool,
    /// Save awaiting delete confirmation, so a misclick cannot destroy a
    /// campaign outright.
    pub confirming_delete: Option<std::path::PathBuf>,
}

/// Draws the load game screen.
pub fn load_game(ui: &mut egui::Ui, screen: &mut LoadGameScreen, actions: &mut Vec<Action>) {
    // Dialogs are context-level, not panel-level, so the context is taken
    // before the panel borrows `ui`.
    let ctx = ui.ctx().clone();

    // Claimed before the central area so a long list of saves cannot push the
    // "Back" button off the bottom of the window.
    egui::Panel::bottom("load game footer")
        .frame(
            egui::Frame::new()
                .fill(theme::BACKGROUND)
                .inner_margin(egui::Margin::symmetric(28, 14)),
        )
        .show(ui, |ui| {
            if ui
                .add_sized([140.0, 40.0], egui::Button::new("Back"))
                .clicked()
            {
                actions.push(Action::ShowMainMenu);
            }
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(theme::BACKGROUND)
                .inner_margin(egui::Margin::symmetric(28, 22)),
        )
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Load Game").size(34.0).strong());
            ui.add_space(12.0);

            if screen.slots.is_empty() {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("No saved campaigns were found.")
                            .color(theme::TEXT_DIM),
                    );
                });
            } else {
                // Collected during the pass and applied afterwards, because the
                // rows borrow `screen.slots` while they draw.
                let mut requested_delete = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for slot in &screen.slots {
                            save_row(
                                ui,
                                slot,
                                screen.confirming_delete.as_deref(),
                                &mut requested_delete,
                                actions,
                            );
                            ui.add_space(8.0);
                        }
                    });
                if let Some(path) = requested_delete {
                    screen.confirming_delete = Some(path);
                }
            }
        });

    // Handled after the list so the borrow of `screen.slots` has ended.
    if let Some(pending) = take_confirmed_delete(&ctx, screen) {
        actions.push(Action::DeleteSave(pending));
    }
}

fn save_row(
    ui: &mut egui::Ui,
    slot: &SaveSlot,
    confirming: Option<&std::path::Path>,
    // Set when the player asks to delete this save. Deleting never happens
    // straight from the button: it goes through a confirmation first, because a
    // misclick here destroys a campaign that cannot be recovered.
    requested_delete: &mut Option<std::path::PathBuf>,
    actions: &mut Vec<Action>,
) {
    let metadata = &slot.metadata;
    let is_confirming = confirming == Some(slot.path.as_path());
    // A save from a newer game stays in the list, greyed out and not loadable:
    // opening it here would write it back in the older format and silently drop
    // what the newer game stored.
    let newer = slot.compat == moc_core::SaveCompat::Newer;

    egui::Frame::new()
        .fill(theme::PANEL_RAISED)
        .stroke(egui::Stroke::new(
            1.0,
            if is_confirming {
                theme::DANGER
            } else {
                theme::BORDER
            },
        ))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(&metadata.name).size(19.0).strong());
                    if newer {
                        ui.label(
                            egui::RichText::new(format!(
                                "Made by a newer version of the game (save format {}). It cannot be \
                                 opened here; your world is untouched.",
                                slot.format
                            ))
                            .color(theme::DANGER)
                            .size(13.0),
                        );
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} — {}",
                            metadata.scenario.title(),
                            metadata.date.to_long_string()
                        ))
                        .color(theme::ACCENT)
                        .size(14.0),
                    );

                    let who = metadata
                        .player_name
                        .clone()
                        .unwrap_or_else(|| "Observer".to_owned());
                    ui.label(
                        egui::RichText::new(format!(
                            "{who} · {} · saved {}",
                            format_playtime(metadata.days_elapsed),
                            format_timestamp(metadata.saved_at)
                        ))
                        .color(theme::TEXT_DIM)
                        .size(13.0),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_sized([44.0, 32.0], egui::Button::new("🗑"))
                        .on_hover_text("Delete this save")
                        .clicked()
                    {
                        *requested_delete = Some(slot.path.clone());
                    }
                    if ui
                        .add_enabled(
                            !newer,
                            egui::Button::new("Load").min_size(egui::vec2(100.0, 32.0)),
                        )
                        .on_disabled_hover_text("Made by a newer version of the game")
                        .clicked()
                    {
                        actions.push(Action::LoadSave(slot.path.clone()));
                    }
                });
            });
        });
}

/// Shows the delete confirmation dialog and returns the path once confirmed.
fn take_confirmed_delete(
    ctx: &egui::Context,
    screen: &mut LoadGameScreen,
) -> Option<std::path::PathBuf> {
    let pending = screen.confirming_delete.clone()?;
    let name = screen
        .slots
        .iter()
        .find(|slot| slot.path == pending)
        .map(|slot| slot.metadata.name.clone())
        .unwrap_or_else(|| "this save".to_owned());

    let mut confirmed = false;
    let mut cancelled = false;

    egui::Window::new("Delete save")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(format!("Permanently delete “{name}”?"));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
                if ui
                    .button(egui::RichText::new("Delete").color(theme::DANGER))
                    .clicked()
                {
                    confirmed = true;
                }
            });
        });

    if cancelled {
        screen.confirming_delete = None;
    }
    if confirmed {
        screen.confirming_delete = None;
        return Some(pending);
    }
    None
}
