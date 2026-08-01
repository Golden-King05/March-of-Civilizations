//! The in-game overlay: the top bar, the pause menu and the save dialog.

use moc_core::{Speed, save};

use super::{Action, format_population, theme};
use crate::session::{GameSession, MapMode};

/// Which modal dialog is open over the world view, if any.
#[derive(Debug, Default, PartialEq)]
pub enum Dialog {
    #[default]
    None,
    /// The escape menu.
    Paused,
    /// Naming a save. Carries the text being edited; empty means the dialog
    /// has not prefilled it from the session yet.
    Save { name: String },
}

/// Draws the whole in-game overlay.
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    dialog: &mut Dialog,
    status: Option<&str>,
    actions: &mut Vec<Action>,
) {
    // Panels attach to the surrounding `Ui`; toasts and dialogs float above
    // everything and attach to the context.
    let ctx = ui.ctx().clone();

    top_bar(ui, session, dialog, actions);
    if let Some(summary) = session.selection_summary() {
        selection_panel(&ctx, &summary);
    }
    if let Some(message) = status {
        status_toast(&ctx, message);
    }
    match dialog {
        Dialog::None => {}
        Dialog::Paused => pause_menu(&ctx, dialog, actions),
        Dialog::Save { .. } => save_dialog(&ctx, session, dialog, actions),
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    session: &GameSession,
    dialog: &mut Dialog,
    actions: &mut Vec<Action>,
) {
    // Tall enough for the two-line date readout: the date at 18pt over the
    // campaign length at 12pt, plus the frame's margins.
    egui::Panel::top("top bar")
        .exact_size(58.0)
        .frame(
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(14, 6))
                .stroke(egui::Stroke::new(1.0, theme::BORDER)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if ui
                    .add_sized([40.0, 34.0], egui::Button::new("☰"))
                    .on_hover_text("Menu (Esc)")
                    .clicked()
                {
                    *dialog = Dialog::Paused;
                }

                ui.separator();
                nation_readout(ui, session);
                ui.separator();
                map_mode_switch(ui, session, actions);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    speed_controls(ui, session, actions);
                    ui.separator();
                    date_readout(ui, session);
                });
            });
        });
}

fn nation_readout(ui: &mut egui::Ui, session: &GameSession) {
    match session.state.player_country() {
        Some(country) => {
            let [r, g, b] = country.color.0;
            // A colour swatch matching the country's map colour, so the top bar
            // and the political map agree at a glance.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(3),
                egui::Color32::from_rgb(r, g, b),
            );
            ui.label(egui::RichText::new(&country.name).size(17.0).strong())
                .on_hover_text(format!(
                    "{}\nPopulation {}",
                    country.tag,
                    format_population(country.population)
                ));
        }
        None => {
            ui.label(
                egui::RichText::new("Observer")
                    .size(17.0)
                    .color(theme::TEXT_DIM)
                    .italics(),
            );
        }
    }
}

fn map_mode_switch(ui: &mut egui::Ui, session: &GameSession, actions: &mut Vec<Action>) {
    // The hierarchy modes need the province layer; without it they would show
    // an empty overlay, so they are disabled rather than silently doing nothing.
    let has_provinces = session.world.provinces.is_some();
    for mode in MapMode::ALL {
        let available = has_provinces || !mode.uses_overlay();
        let response = ui.add_enabled(
            available,
            egui::Button::selectable(session.map_mode == mode, mode.label()),
        );
        if response.clicked() {
            actions.push(Action::SetMapMode(mode));
        }
        if !available {
            response.on_hover_text("No province map is loaded");
        }
    }
}

fn date_readout(ui: &mut egui::Ui, session: &GameSession) {
    let date = session.state.date;
    ui.vertical(|ui| {
        // The two lines are one readout, so they sit tight against each other
        // rather than taking the default gap between separate widgets.
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            egui::RichText::new(date.to_long_string())
                .size(18.0)
                .color(theme::ACCENT)
                .strong(),
        );
        ui.label(
            egui::RichText::new(if session.state.is_finished() {
                "Campaign ended".to_owned()
            } else {
                super::format_playtime(session.state.days_elapsed)
            })
            .size(12.0)
            .color(theme::TEXT_DIM),
        );
    });
}

fn speed_controls(ui: &mut egui::Ui, session: &GameSession, actions: &mut Vec<Action>) {
    let clock = &session.state.clock;

    // Highest speed on the right, matching the direction the numbers run.
    for level in (1..=5u8).rev() {
        let speed = Speed::from_level(level);
        let active = clock.speed() == speed;
        if ui
            .add_sized(
                [30.0, 30.0],
                egui::Button::selectable(active, level.to_string()),
            )
            .on_hover_text(format!("Speed {level}"))
            .clicked()
        {
            actions.push(Action::SetSpeed(speed));
        }
    }

    let (glyph, tooltip) = if clock.is_paused() {
        ("▶", "Resume (Space)")
    } else {
        ("⏸", "Pause (Space)")
    };
    if ui
        .add_sized([40.0, 32.0], egui::Button::new(glyph))
        .on_hover_text(tooltip)
        .clicked()
    {
        actions.push(Action::TogglePause);
    }
}

/// Shows what the player has selected, walked all the way up the hierarchy.
fn selection_panel(ctx: &egui::Context, summary: &str) {
    egui::Area::new(egui::Id::new("selection"))
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(16.0, -16.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Selected")
                            .size(12.0)
                            .color(theme::TEXT_DIM),
                    );
                    ui.label(egui::RichText::new(summary).size(15.0).color(theme::ACCENT));
                });
        });
}

fn status_toast(ctx: &egui::Context, message: &str) {
    egui::Area::new(egui::Id::new("status toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -32.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL_RAISED)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(message).size(15.0));
                });
        });
}

fn pause_menu(ctx: &egui::Context, dialog: &mut Dialog, actions: &mut Vec<Action>) {
    let mut close = false;

    egui::Window::new("Menu")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(240.0);
            ui.vertical_centered_justified(|ui| {
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Resume"))
                    .clicked()
                {
                    close = true;
                }
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Save Game"))
                    .clicked()
                {
                    // An empty name means "prefill from the session", which the
                    // save dialog does on its first draw.
                    *dialog = Dialog::Save {
                        name: String::new(),
                    };
                }
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Load Game"))
                    .clicked()
                {
                    actions.push(Action::ShowLoadGame);
                }
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(
                            egui::RichText::new("Abandon Campaign").color(theme::DANGER),
                        ),
                    )
                    .on_hover_text("Return to the main menu. Unsaved progress is lost.")
                    .clicked()
                {
                    actions.push(Action::AbandonGame);
                }
                if ui
                    .add_sized([220.0, 38.0], egui::Button::new("Quit to Desktop"))
                    .clicked()
                {
                    actions.push(Action::Quit);
                }
            });
        });

    if close {
        *dialog = Dialog::None;
    }
}

fn save_dialog(
    ctx: &egui::Context,
    session: &GameSession,
    dialog: &mut Dialog,
    actions: &mut Vec<Action>,
) {
    let Dialog::Save { name } = dialog else {
        return;
    };
    // The pause menu opens this with an empty name; fill it in on first draw so
    // the dialog does not need to know the session.
    if name.is_empty() {
        *name = session.save_name.clone();
    }

    let mut submit = false;
    let mut cancel = false;

    egui::Window::new("Save Campaign")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label("Save name");
            let field = ui.add(
                egui::TextEdit::singleline(name)
                    .desired_width(f32::INFINITY)
                    .hint_text("Campaign name"),
            );
            // Focus the field when the dialog opens, but only while nothing
            // else holds focus — re-requesting it every frame would fight the
            // buttons for it and make Enter impossible to observe.
            if ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }

            // Validate as the player types, using the same rule the save layer
            // enforces, so an invalid name is caught before the write.
            let validity = save::sanitize_name(name);
            if let Err(problem) = &validity {
                ui.colored_label(theme::DANGER, problem.to_string());
            } else {
                ui.label(
                    egui::RichText::new("Overwrites any existing save with the same name.")
                        .size(12.0)
                        .color(theme::TEXT_DIM),
                );
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                // Enter saves, as long as the name is one the save layer will
                // accept.
                let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                let clicked = ui
                    .add_enabled(validity.is_ok(), egui::Button::new("Save"))
                    .clicked();
                if (clicked || enter) && validity.is_ok() {
                    submit = true;
                }
            });
        });

    if submit {
        actions.push(Action::SaveGame(name.clone()));
    }
    if cancel || submit {
        *dialog = Dialog::None;
    }
}
