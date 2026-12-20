//! Choosing a nation once the world has opened.
//!
//! A new campaign opens on the map with the clock stopped and nobody in charge. The player picks a nation by
//! clicking any country on the map, or opens the list from the button at the top right, whose search box sits at
//! the very top of it, and clicks a name there. Either way the campaign carries on as that country.

use super::{Action, format_population, kit, theme};
use crate::session::GameSession;
use moc_core::tr;

/// The country list: whether it is open, and what is typed in its search box.
#[derive(Debug, Default)]
pub struct NationPicker {
    pub open: bool,
    pub search: String,
    /// Whether the game settings window is open over everything.
    pub settings_open: bool,
}

impl NationPicker {
    /// Closes the list and clears what was searched for.
    pub fn reset(&mut self) {
        self.open = false;
        self.search.clear();
        self.settings_open = false;
    }
}

/// The button at the top right that opens and closes the list of countries.
pub fn button(ui: &mut egui::Ui, picker: &mut NationPicker) {
    if ui
        .add_sized(
            [118.0, 32.0],
            egui::Button::selectable(
                picker.open,
                egui::RichText::new(tr!("nation_picker.button.countries")).size(15.0),
            ),
        )
        .on_hover_text(tr!("nation_picker.button.every_country_with_search"))
        .clicked()
    {
        picker.open = !picker.open;
    }
}

/// The notice under the top bar: pick a nation off the map or the list, or just watch.
pub fn banner(ctx: &egui::Context, actions: &mut Vec<Action>) {
    egui::Area::new(egui::Id::new("nation banner"))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::panel().gamma_multiply(0.94))
                .stroke(egui::Stroke::new(1.0, theme::border_strong()))
                .corner_radius(egui::CornerRadius::same(theme::rounding() + 2))
                .inner_margin(egui::Margin::symmetric(24, 14))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(tr!("nation_picker.banner.choose_your_nation"))
                                .font(theme::display(26.0))
                                .color(theme::accent_hi()),
                        );
                        ui.label(
                            egui::RichText::new(tr!(
                                "nation_picker.banner.click_any_country_map_or"
                            ))
                            .size(14.0)
                            .color(theme::text()),
                        );
                        ui.add_space(4.0);
                        if ui
                            .small_button(tr!("nation_picker.banner.just_watch_without_nation"))
                            .on_hover_text(tr!(
                                "nation_picker.banner.observe_campaign_without_country_your"
                            ))
                            .clicked()
                        {
                            actions.push(Action::Observe);
                        }
                    });
                });
        });
}

/// The countries, in the order the list shows them, each with its name, tag and the people it begins with.
pub fn entries(session: &GameSession) -> Vec<Entry> {
    let year = session.state.scenario.start_date().year();
    let disputed = session.state.disputed_countries_enabled;
    let mut entries: Vec<Entry> = session
        .world
        .playable_countries()
        .filter(|country| session.state.countries.contains_key(&country.tag))
        .map(|country| Entry {
            tag: country.tag,
            name: country.name.clone(),
            color: country.color.0,
            people: session
                .world
                .country_population(year, country.tag, disputed),
        })
        .collect();
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    entries
}

/// One country in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub tag: moc_core::CountryTag,
    pub name: String,
    pub color: [u8; 3],
    pub people: u64,
}

/// Whether an entry answers a search: any part of its name or its tag, in any case.
pub fn matches(entry: &Entry, search: &str) -> bool {
    let needle = search.trim().to_lowercase();
    needle.is_empty()
        || entry.name.to_lowercase().contains(&needle)
        || entry.tag.as_str().to_lowercase().contains(&needle)
}

/// The list of countries, as a window under the button, with the search box at the very top.
pub fn list(
    ctx: &egui::Context,
    picker: &mut NationPicker,
    session: &GameSession,
    actions: &mut Vec<Action>,
) {
    if !picker.open {
        return;
    }
    egui::Area::new(egui::Id::new("nation list"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-14.0, 66.0))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(330.0);
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut picker.search)
                            .hint_text(tr!("nation_picker.list.search_country"))
                            .desired_width(f32::INFINITY),
                    );
                    if picker.open && !search.has_focus() && picker.search.is_empty() {
                        search.request_focus();
                    }
                    ui.add_space(6.0);
                    let all = entries(session);
                    let shown: Vec<&Entry> = all
                        .iter()
                        .filter(|entry| matches(entry, &picker.search))
                        .collect();
                    // The same height however many countries match, so that what is under the list stays put.
                    let height = (ctx.content_rect().height() - 250.0).clamp(160.0, 560.0);
                    egui::ScrollArea::vertical()
                        .min_scrolled_height(height)
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for entry in &shown {
                                row(ui, entry, picker, actions);
                            }
                            if shown.is_empty() {
                                ui.label(
                                    egui::RichText::new(tr!(
                                        "nation_picker.list.no_country_matches_that_search"
                                    ))
                                    .color(theme::text_dim())
                                    .italics(),
                                );
                            }
                        });
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(tr!(
                            "nation_picker.list.shown_all_countries",
                            shown = shown.len(),
                            value1 = all.len()
                        ))
                        .size(11.0)
                        .color(theme::text_dim()),
                    );
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    footer(ui, picker);
                });
        });
}

/// What is under the list: three round buttons side by side. Only the middle one is built so far, the gear
/// that opens the game's settings; the others wait for what is to go in them.
fn footer(ui: &mut egui::Ui, picker: &mut NationPicker) {
    let size = 36.0;
    let gap = 22.0;
    let width = 3.0 * size + 2.0 * gap;
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        ui.spacing_mut().item_spacing.x = gap;
        for slot in 0..3 {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
            let built = slot == 1;
            let active = built && picker.settings_open;
            let fill = if active {
                theme::accent().gamma_multiply(0.3)
            } else if built && response.hovered() {
                theme::panel_raised()
            } else {
                theme::panel_raised().gamma_multiply(0.55)
            };
            let line = if built {
                theme::accent()
            } else {
                theme::border()
            };
            ui.painter().circle(
                rect.center(),
                size / 2.0,
                fill,
                egui::Stroke::new(1.0, line),
            );
            if built {
                paint_gear(ui.painter(), rect.center(), theme::text());
                if response
                    .on_hover_text(tr!("nation_picker.footer.game_settings"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    picker.settings_open = !picker.settings_open;
                }
            } else {
                ui.painter().circle_filled(
                    rect.center(),
                    3.0,
                    theme::text_dim().gamma_multiply(0.7),
                );
                response.on_hover_text(tr!("nation_picker.footer.not_built_yet"));
            }
        }
    });
}

/// A gear, drawn with shapes because the font has none: a ring of teeth around a disc with a hole in it.
fn paint_gear(painter: &egui::Painter, centre: egui::Pos2, colour: egui::Color32) {
    let teeth = 8;
    for tooth in 0..teeth {
        let angle = std::f32::consts::TAU * tooth as f32 / teeth as f32;
        let direction = egui::vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [centre + direction * 7.0, centre + direction * 12.0],
            egui::Stroke::new(4.0, colour),
        );
    }
    painter.circle_filled(centre, 9.0, colour);
    painter.circle_filled(centre, 3.5, theme::panel());
}

/// The game settings window: over everything in the middle of the screen, with the world behind it dimmed
/// and out of reach. The switches are for the game about to be played, not for the program.
pub fn settings_window(
    ctx: &egui::Context,
    picker: &mut NationPicker,
    session: &GameSession,
    actions: &mut Vec<Action>,
) {
    if !picker.settings_open {
        return;
    }
    let screen = ctx.content_rect();
    // A modal: the world behind it is dimmed and cannot be reached, and a click outside it, or Escape,
    // closes it.
    let response = egui::Modal::new(egui::Id::new("game settings"))
        .backdrop_color(egui::Color32::from_black_alpha(170))
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .stroke(egui::Stroke::new(1.0, theme::border_strong()))
                .corner_radius(egui::CornerRadius::same(theme::rounding() + 4))
                .inner_margin(egui::Margin::same(24)),
        )
        .show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(
                egui::RichText::new(tr!("nation_picker.settings_window.game_settings"))
                    .font(theme::display(30.0))
                    .color(theme::text()),
            );
            ui.label(
                egui::RichText::new(tr!("nation_picker.settings_window.game_you_are_about_play"))
                    .size(14.0)
                    .color(theme::text_dim()),
            );
            ui.add_space(12.0);
            egui::ScrollArea::vertical()
                .max_height((screen.height() - 260.0).max(200.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for setting in moc_core::Setting::ALL {
                        setting_row(ui, session, setting, actions);
                        ui.add_space(10.0);
                    }
                });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(6.0);
            let mut done = false;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                done =
                    kit::button_primary(ui, &tr!("nation_picker.settings_window.done")).clicked();
            });
            done
        });
    if response.inner || response.should_close() {
        picker.settings_open = false;
    }
}

/// One switch, with what it does under it.
fn setting_row(
    ui: &mut egui::Ui,
    session: &GameSession,
    setting: moc_core::Setting,
    actions: &mut Vec<Action>,
) {
    // A setting that decides how the world is built can no longer be changed once the campaign has begun.
    let locked = setting.is_fixed_once_begun() && !session.choosing_nation;
    let mut on = session.state.setting(setting);
    let was = on;
    // So that an empty box is still a box against the dark window.
    ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, theme::text_dim());
    ui.visuals_mut().widgets.inactive.bg_fill = theme::panel_raised();
    ui.add_enabled_ui(!locked, |ui| match setting.modes() {
        // A choice between two ways of playing, not a switch.
        Some((off, on_name)) => {
            ui.label(
                egui::RichText::new(setting.label())
                    .size(17.0)
                    .color(theme::text()),
            );
            ui.horizontal(|ui| {
                ui.radio_value(&mut on, false, egui::RichText::new(off).size(15.0));
                ui.add_space(14.0);
                ui.radio_value(&mut on, true, egui::RichText::new(on_name).size(15.0));
            });
        }
        None => {
            ui.checkbox(
                &mut on,
                egui::RichText::new(setting.label())
                    .size(17.0)
                    .color(theme::text()),
            );
        }
    });
    ui.label(
        egui::RichText::new(setting.description())
            .size(13.0)
            .color(theme::text_dim()),
    );
    if setting.is_fixed_once_begun() {
        ui.label(
            egui::RichText::new(if locked {
                tr!("nation_picker.setting_row.fixed_campaign_has_begun")
            } else {
                tr!("nation_picker.setting_row.changing_it_builds_world_again")
            })
            .size(12.0)
            .color(theme::warn())
            .italics(),
        );
    }
    if on != was {
        actions.push(Action::SetSetting(setting, on));
    }
}

fn row(ui: &mut egui::Ui, entry: &Entry, picker: &mut NationPicker, actions: &mut Vec<Action>) {
    let height = 26.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(4), theme::panel_raised());
    }
    let [r, g, b] = entry.color;
    let swatch = egui::Rect::from_min_size(
        rect.left_center() + egui::vec2(6.0, -7.0),
        egui::vec2(14.0, 14.0),
    );
    ui.painter().rect_filled(
        swatch,
        egui::CornerRadius::same(3),
        theme::adapt(egui::Color32::from_rgb(r, g, b)),
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(28.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &entry.name,
        egui::FontId::proportional(14.0),
        theme::text(),
    );
    if entry.people > 0 {
        ui.painter().text(
            rect.right_center() - egui::vec2(8.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            format_population(entry.people),
            egui::FontId::proportional(12.0),
            theme::text_dim(),
        );
    }
    if response.clicked() {
        actions.push(Action::ChooseNation(entry.tag));
        picker.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, tag: &str) -> Entry {
        Entry {
            tag: moc_core::CountryTag::new(tag).unwrap(),
            name: name.to_owned(),
            color: [1, 2, 3],
            people: 10,
        }
    }

    #[test]
    fn a_search_matches_any_part_of_a_name_or_the_tag_in_any_case() {
        let france = entry("France", "FRA");
        assert!(matches(&france, ""));
        assert!(matches(&france, "  "));
        assert!(matches(&france, "ran"));
        assert!(matches(&france, "FRA"));
        assert!(matches(&france, "fr"));
        assert!(!matches(&france, "germany"));
        assert!(matches(&entry("United States of America", "USA"), "states"));
    }

    #[test]
    fn the_picker_draws_open_and_empty() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut picker = NationPicker::default();
        let mut actions = Vec::new();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            button(ui, &mut picker);
            banner(ui.ctx(), &mut actions);
        });
        picker.open = true;
        picker.search = "x".to_owned();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            button(ui, &mut picker);
        });
        picker.reset();
        assert!(!picker.open && picker.search.is_empty());
        assert!(actions.is_empty());
    }
}
