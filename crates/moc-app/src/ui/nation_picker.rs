//! Choosing a nation once the world has opened.
//!
//! A new campaign opens on the map with the clock stopped and nobody in charge. The player picks a nation by
//! clicking any country on the map, or opens the list from the button at the top right, whose search box sits at
//! the very top of it, and clicks a name there. Either way the campaign carries on as that country.

use super::{Action, format_population, theme};
use crate::session::GameSession;

/// The country list: whether it is open, and what is typed in its search box.
#[derive(Debug, Default)]
pub struct NationPicker {
    pub open: bool,
    pub search: String,
}

impl NationPicker {
    /// Closes the list and clears what was searched for.
    pub fn reset(&mut self) {
        self.open = false;
        self.search.clear();
    }
}

/// The button at the top right that opens and closes the list of countries.
pub fn button(ui: &mut egui::Ui, picker: &mut NationPicker) {
    if ui
        .add_sized(
            [118.0, 32.0],
            egui::Button::selectable(picker.open, egui::RichText::new("Countries").size(15.0)),
        )
        .on_hover_text("Every country, with a search")
        .clicked()
    {
        picker.open = !picker.open;
    }
}

/// The notice under the top bar: pick a nation off the map or the list, or just watch.
pub fn banner(ctx: &egui::Context, actions: &mut Vec<Action>) {
    egui::Area::new(egui::Id::new("nation banner"))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL.gamma_multiply(0.94))
                .stroke(egui::Stroke::new(1.0, theme::ACCENT))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("Choose your nation")
                                .size(20.0)
                                .color(theme::ACCENT)
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Click any country on the map, or find it in the list at the top right.",
                            )
                            .size(14.0)
                            .color(theme::TEXT),
                        );
                        ui.add_space(4.0);
                        if ui
                            .small_button("Just watch, without a nation")
                            .on_hover_text("Observe the campaign without a country of your own")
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
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(330.0);
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut picker.search)
                            .hint_text("Search for a country")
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
                    let height = (ctx.content_rect().height() - 190.0).clamp(160.0, 560.0);
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for entry in &shown {
                                row(ui, entry, picker, actions);
                            }
                            if shown.is_empty() {
                                ui.label(
                                    egui::RichText::new("No country matches that search.")
                                        .color(theme::TEXT_DIM)
                                        .italics(),
                                );
                            }
                        });
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(format!("{} of {} countries", shown.len(), all.len()))
                            .size(11.0)
                            .color(theme::TEXT_DIM),
                    );
                });
        });
}

fn row(ui: &mut egui::Ui, entry: &Entry, picker: &mut NationPicker, actions: &mut Vec<Action>) {
    let height = 26.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(4), theme::PANEL_RAISED);
    }
    let [r, g, b] = entry.color;
    let swatch = egui::Rect::from_min_size(
        rect.left_center() + egui::vec2(6.0, -7.0),
        egui::vec2(14.0, 14.0),
    );
    ui.painter().rect_filled(
        swatch,
        egui::CornerRadius::same(3),
        egui::Color32::from_rgb(r, g, b),
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(28.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &entry.name,
        egui::FontId::proportional(14.0),
        theme::TEXT,
    );
    if entry.people > 0 {
        ui.painter().text(
            rect.right_center() - egui::vec2(8.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            format_population(entry.people),
            egui::FontId::proportional(12.0),
            theme::TEXT_DIM,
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
