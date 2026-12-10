//! The out-of-game screens: main menu, new game and load game.

use moc_core::{SaveSlot, ScenarioId};

use super::{Action, card, format_playtime, format_timestamp, menu_button, theme};
use crate::world::WorldLoader;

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
    /// The time period picked, if one has been. Nothing is picked when the screen opens: the periods sit in
    /// the middle of it, and picking one sends them up to the top.
    pub scenario: Option<ScenarioId>,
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
            scenario: None,
            options_open: false,
            disable_end_date: false,
            // On by default: an old feature that already existed on the map
            // and only this new toggle turns off.
            enable_disputed_countries: true,
        }
    }
}

/// How long the periods take to move up to the top, and back, in seconds.
const SLIDE_SECONDS: f32 = 0.45;
/// The room kept at the top for the back button.
const TOP_ROW: f32 = 64.0;
/// The size of a period's card in the middle of the screen, and when it has moved up.
const CARD_SIZE: egui::Vec2 = egui::vec2(380.0, 128.0);
const CARD_SIZE_UP: egui::Vec2 = egui::vec2(380.0, 72.0);

/// Draws the new game screen.
///
/// The time periods sit in the middle of the screen. Picking one sends it up to the top, where a back button
/// brings them all down again, and shows what is going on in the world then with a Start button under it.
/// Starting opens the world, where the player picks a nation off the map.
pub fn new_game(
    ui: &mut egui::Ui,
    screen: &mut NewGameScreen,
    loader: &WorldLoader,
    actions: &mut Vec<Action>,
) {
    options_popup(ui.ctx(), screen);

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(theme::BACKGROUND))
        .show(ui, |ui| {
            let area = ui.max_rect();
            let picked = screen.scenario;
            // 0 with the periods in the middle, 1 with the picked one at the top.
            let up = ui.ctx().animate_bool_with_time_and_easing(
                egui::Id::new("period picker"),
                picked.is_some(),
                SLIDE_SECONDS,
                egui::emath::easing::cubic_out,
            );

            top_row(ui, area, screen, actions);

            // The title above the periods fades as they leave it.
            if up < 0.99 {
                let mut heading = ui.new_child(egui::UiBuilder::new().max_rect(
                    egui::Rect::from_center_size(
                        egui::pos2(area.center().x, area.center().y - CARD_SIZE.y / 2.0 - 70.0),
                        egui::vec2(area.width(), 50.0),
                    ),
                ));
                heading.set_opacity(1.0 - up);
                heading.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Choose a time period")
                            .size(34.0)
                            .color(theme::TEXT)
                            .strong(),
                    );
                });
            }

            period_cards(ui, area, screen, up);

            // What is going on, and Start: they arrive once the period is most of the way up.
            if let Some(id) = picked {
                let arrive = ((up - 0.5) / 0.5).clamp(0.0, 1.0);
                if arrive > 0.0 {
                    situation(ui, area, id, arrive, screen, loader, actions);
                }
            }
        });
}

/// The back button at the top left, and the options button at the top right.
///
/// Back means one step: with a period picked it brings every period back down; with none it leaves for the main
/// menu.
fn top_row(
    ui: &mut egui::Ui,
    area: egui::Rect,
    screen: &mut NewGameScreen,
    actions: &mut Vec<Action>,
) {
    let margin = 20.0;
    let back = egui::Rect::from_min_size(
        area.min + egui::vec2(margin, margin),
        egui::vec2(96.0, 34.0),
    );
    if ui
        .put(
            back,
            egui::Button::new(egui::RichText::new("‹  Back").size(16.0)),
        )
        .on_hover_text(if screen.scenario.is_some() {
            "See all the time periods"
        } else {
            "Back to the main menu"
        })
        .clicked()
    {
        if screen.scenario.is_some() {
            screen.scenario = None;
        } else {
            actions.push(Action::ShowMainMenu);
        }
    }
    let options = egui::Rect::from_min_size(
        egui::pos2(area.right() - margin - 96.0, area.top() + margin),
        egui::vec2(96.0, 34.0),
    );
    if ui
        .put(
            options,
            egui::Button::new(egui::RichText::new("Options").size(16.0)),
        )
        .clicked()
    {
        screen.options_open = !screen.options_open;
    }
}

/// The time periods: side by side in the middle of the screen, and when one is picked, that one moves up to the
/// top while the others fade away.
fn period_cards(ui: &mut egui::Ui, area: egui::Rect, screen: &mut NewGameScreen, up: f32) {
    let periods = ScenarioId::ALL;
    let gap = 24.0;
    let row_width = periods.len() as f32 * CARD_SIZE.x + (periods.len() as f32 - 1.0) * gap;
    let left = area.center().x - row_width / 2.0;
    let middle_y = area.center().y;
    let top_y = area.top() + TOP_ROW + CARD_SIZE_UP.y / 2.0 + 6.0;
    let size = CARD_SIZE + (CARD_SIZE_UP - CARD_SIZE) * up;

    for (index, id) in periods.into_iter().enumerate() {
        let chosen = screen.scenario == Some(id);
        if !chosen && up > 0.98 {
            continue;
        }
        let slot_x = left + index as f32 * (CARD_SIZE.x + gap) + CARD_SIZE.x / 2.0;
        let (centre_x, centre_y, alpha) = if chosen {
            (
                slot_x + (area.center().x - slot_x) * up,
                middle_y + (top_y - middle_y) * up,
                1.0,
            )
        } else {
            (slot_x, middle_y, 1.0 - up)
        };
        let rect = egui::Rect::from_center_size(egui::pos2(centre_x, centre_y), size);
        let definition = id.definition();

        let mut card = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        card.set_opacity(alpha);
        egui::Frame::new()
            .fill(if chosen {
                theme::ACCENT.gamma_multiply(0.22)
            } else {
                theme::PANEL_RAISED
            })
            .stroke(egui::Stroke::new(
                if chosen { 2.0 } else { 1.0 },
                if chosen { theme::ACCENT } else { theme::BORDER },
            ))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(16))
            .show(&mut card, |ui| {
                ui.set_min_size(size - egui::vec2(32.0, 32.0));
                ui.set_max_size(size - egui::vec2(32.0, 32.0));
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(definition.title)
                            .size(24.0 - 3.0 * up)
                            .color(theme::TEXT)
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new(definition.summary)
                            .size(15.0)
                            .color(theme::ACCENT),
                    );
                });
            });

        // The whole card is the click target.
        let response = ui.interact(rect, egui::Id::new(("period", index)), egui::Sense::click());
        if response.clicked() && screen.scenario.is_none() {
            screen.scenario = Some(id);
        }
        if screen.scenario.is_none() {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
}

/// What is going on in the world in the picked period, in a short paragraph, with a Start button under it.
fn situation(
    ui: &mut egui::Ui,
    area: egui::Rect,
    id: ScenarioId,
    arrive: f32,
    screen: &NewGameScreen,
    loader: &WorldLoader,
    actions: &mut Vec<Action>,
) {
    let definition = id.definition();
    let top = area.top() + TOP_ROW + CARD_SIZE_UP.y + 70.0;
    let rect = egui::Rect::from_center_size(
        egui::pos2(
            area.center().x,
            top + (area.bottom() - top) * 0.3 + (1.0 - arrive) * 18.0,
        ),
        egui::vec2(640.0_f32.min(area.width() - 40.0), 320.0),
    );
    let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    panel.set_opacity(arrive);
    panel.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(definition.description)
                .size(19.0)
                .color(theme::TEXT),
        );
        ui.add_space(30.0);
        // The world must be tessellated before a campaign can start, so the
        // button waits on the background load rather than the player waiting on
        // a frozen window earlier.
        let ready = loader.ready().is_some();
        let start = ui.add_enabled(
            ready,
            egui::Button::new(egui::RichText::new("Start").size(22.0).strong())
                .min_size(egui::vec2(240.0, 52.0)),
        );
        if start.clicked() {
            actions.push(Action::StartGame {
                scenario: id,
                player: None,
                disable_end_date: screen.disable_end_date,
                enable_disputed_countries: screen.enable_disputed_countries,
            });
        }
        if !ready {
            if let Some(error) = loader.error() {
                ui.add_space(8.0);
                ui.colored_label(theme::DANGER, "The world map could not be loaded.");
                ui.label(egui::RichText::new(error).size(13.0).color(theme::TEXT_DIM));
            } else {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(egui::RichText::new("Preparing the world…").color(theme::TEXT_DIM));
                });
            }
        }
    });
}

/// The new game screen's options popup, opened from its "Options" button.
///
/// A floating window rather than a column: everything in it applies equally
/// whichever period is picked.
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
        });
    if !open {
        screen.options_open = false;
    }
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
