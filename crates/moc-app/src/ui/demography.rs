//! How a population is changing: the growth card on a province's overview, the detail on its Stats
//! tab, and the same figures for a whole country.
//!
//! All of it reads a [`PopulationChange`]: the yearly births, deaths and moves the game keeps for
//! every province and country. Nothing here works anything out beyond rates and signs.

use moc_core::tr;
use moc_core::{PopulationChange, VitalSigns};

use super::{format_population, theme, widgets};

/// A change in people with its sign: `+1,240`, `−30`, or `0`. The minus is a real one, not a hyphen.
pub fn signed_people(people: f64) -> String {
    let whole = people.round();
    if whole == 0.0 {
        return "0".to_owned();
    }
    let digits = format_population(whole.abs() as u64);
    if whole > 0.0 {
        format!("+{digits}")
    } else {
        format!("\u{2212}{digits}")
    }
}

/// A rate of change in per cent with its sign, to two places: `+0.42%`.
pub fn signed_percent(percent: f64) -> String {
    let text = format!("{:.2}", percent.abs());
    if text == "0.00" {
        "0.00%".to_owned()
    } else if percent > 0.0 {
        format!("+{text}%")
    } else {
        format!("\u{2212}{text}%")
    }
}

/// What colour a change reads in: good news green, bad red, and nothing in the middle.
fn tone(people: f64) -> egui::Color32 {
    if people.round() > 0.0 {
        theme::good()
    } else if people.round() < 0.0 {
        theme::danger()
    } else {
        theme::text_dim()
    }
}

/// One word for how a people is doing, and its colour.
fn verdict(change: &PopulationChange) -> (String, egui::Color32) {
    // Within a twentieth of a per cent is steady: a few weeks of births and deaths do not make a trend.
    let growth = change.growth_percent();
    if growth > 0.05 {
        (tr!("demography.verdict.growing"), theme::good())
    } else if growth < -0.05 {
        (tr!("demography.verdict.shrinking"), theme::danger())
    } else {
        (tr!("demography.verdict.steady"), theme::text_dim())
    }
}

/// What to say before a week has been measured.
pub fn unmeasured(ui: &mut egui::Ui) {
    widgets::caption(
        ui,
        &tr!("demography.unmeasured.not_measured_yet_births_deaths"),
    );
}

/// The growth card: how much the people are growing, and from where.
pub fn growth_card(ui: &mut egui::Ui, change: &PopulationChange) {
    if change.people == 0 {
        return;
    }
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::caption(ui, &tr!("demography.growth.heading"));
                if change.measured {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (word, colour) = verdict(change);
                        widgets::chip(ui, &word, colour);
                    });
                }
            });
            if !change.measured {
                unmeasured(ui);
                return;
            }
            ui.label(
                egui::RichText::new(tr!(
                    "demography.growth_card.growth_percent_year",
                    growth_percent = signed_percent(change.growth_percent())
                ))
                .font(theme::display(26.0))
                .color(tone(change.net())),
            );
            widgets::caption(
                ui,
                tr!(
                    "demography.growth_card.net_people_year",
                    net = signed_people(change.net())
                ),
            );
            ui.add_space(4.0);
            sources(ui, change);
        });
}

/// Where the change comes from, a line each: births, deaths, and migration.
fn sources(ui: &mut egui::Ui, change: &PopulationChange) {
    for (label, people, colour) in [
        (
            tr!("demography.sources.births"),
            f64::from(change.flow.births),
            theme::good(),
        ),
        (
            tr!("demography.sources.deaths"),
            -f64::from(change.flow.deaths),
            theme::danger(),
        ),
        (
            tr!("demography.sources.migration"),
            change.net_migration(),
            tone(change.net_migration()),
        ),
    ] {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .size(13.0)
                    .color(theme::text_dim()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(signed_people(people))
                        .size(14.0)
                        .color(colour),
                );
            });
        });
    }
}

/// Births against deaths, as two bars on one scale, in people a year per thousand.
fn rates(ui: &mut egui::Ui, change: &PopulationChange) {
    let (births, deaths) = (change.birth_rate(), change.death_rate());
    // One scale for both, so the longer bar is the larger rate, with a little room over the top.
    let scale = births.max(deaths).max(1.0) * 1.2;
    for (label, rate, colour) in [
        (tr!("demography.rates.birth_rate"), births, theme::good()),
        (tr!("demography.rates.death_rate"), deaths, theme::danger()),
    ] {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .size(13.0)
                    .color(theme::text_dim()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(tr!(
                        "demography.rates.rate_per_1_000",
                        rate = moc_core::i18n::number((rate) as f64, 1)
                    ))
                    .size(14.0)
                    .color(theme::text()),
                );
            });
        });
        widgets::meter(ui, (rate / scale) as f32, colour);
        ui.add_space(4.0);
    }
}

/// A line of what the model says of the people: children a woman has, how long a newborn lives, the
/// median age.
fn signs(ui: &mut egui::Ui, signs: Option<&VitalSigns>) {
    let Some(signs) = signs else {
        return;
    };
    row(
        ui,
        &tr!("demography.signs.children_per_woman"),
        &format!("{:.2}", signs.children_per_woman),
        theme::text(),
    );
    row(
        ui,
        &tr!("demography.signs.life_expectancy"),
        &tr!(
            "demography.signs.life_expectancy_years",
            life_expectancy = moc_core::i18n::number((signs.life_expectancy) as f64, 1)
        ),
        theme::text(),
    );
    row(
        ui,
        &tr!("demography.signs.median_age"),
        &tr!(
            "demography.signs.median_age_years",
            median_age = moc_core::i18n::number((signs.median_age) as f64, 1)
        ),
        theme::text(),
    );
    ui.add_space(4.0);
}

/// Everything: the rates, what they add up to, and each way people move. For the Stats tab.
pub fn detail(ui: &mut egui::Ui, change: &PopulationChange, vitals: Option<&VitalSigns>) {
    if change.people == 0 {
        widgets::caption(ui, &tr!("demography.detail.nobody_lives_here"));
        return;
    }
    if !change.measured {
        unmeasured(ui);
        return;
    }
    signs(ui, vitals);
    rates(ui, change);
    row(
        ui,
        &tr!("demography.detail.natural_increase"),
        &tr!(
            "demography.detail.natural_increase_year",
            natural_increase = signed_people(change.natural_increase())
        ),
        tone(change.natural_increase()),
    );
    ui.add_space(4.0);
    widgets::caption(ui, &tr!("demography.detail.migration_year"));
    row(
        ui,
        &tr!("demography.detail.came_from_other_provinces"),
        &signed_people(f64::from(change.flow.moved_in)),
        tone(f64::from(change.flow.moved_in)),
    );
    row(
        ui,
        &tr!("demography.detail.went_other_provinces"),
        &signed_people(-f64::from(change.flow.moved_out)),
        tone(-f64::from(change.flow.moved_out)),
    );
    row(
        ui,
        &tr!("demography.detail.came_from_abroad"),
        &signed_people(f64::from(change.flow.arrived)),
        tone(f64::from(change.flow.arrived)),
    );
    row(
        ui,
        &tr!("demography.detail.left_country"),
        &signed_people(-f64::from(change.flow.exits)),
        tone(-f64::from(change.flow.exits)),
    );
    row(
        ui,
        &tr!("demography.detail.net_migration"),
        &tr!(
            "demography.detail.net_migration_value",
            people = signed_people(change.net_migration()),
            rate = moc_core::i18n::signed(f64::from(change.migration_rate()), 1)
        ),
        tone(change.net_migration()),
    );
    ui.add_space(4.0);
    row(
        ui,
        &tr!("demography.detail.total_growth"),
        &format!(
            "{}  ({})",
            signed_people(change.net()),
            signed_percent(change.growth_percent())
        ),
        tone(change.net()),
    );
}

/// A label on the left and a coloured figure on the right.
fn row(ui: &mut egui::Ui, label: &str, value: &str, colour: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(13.0)
                .color(theme::text_dim()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).size(14.0).color(colour));
        });
    });
}

/// The country's own panel: its people, how fast they are growing, and where the growth comes from.
pub fn country_panel_contents(
    ui: &mut egui::Ui,
    name: &str,
    change: &PopulationChange,
    vitals: Option<&VitalSigns>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tr!(
                "demography.country_panel_contents.population_name",
                name = name
            ))
            .size(15.0)
            .color(theme::text())
            .strong(),
        );
    });
    ui.add_space(6.0);
    ui.columns(3, |columns| {
        columns[0].label(
            egui::RichText::new(format_population(change.people))
                .size(30.0)
                .color(theme::text())
                .strong(),
        );
        if change.measured {
            columns[0].label(
                egui::RichText::new(tr!(
                    "demography.country_panel_contents.growth_percent_year",
                    growth_percent = signed_percent(change.growth_percent())
                ))
                .size(18.0)
                .color(tone(change.net()))
                .strong(),
            );
            widgets::caption(
                &mut columns[0],
                tr!(
                    "demography.country_panel_contents.net_people_year",
                    net = signed_people(change.net())
                ),
            );
        } else {
            unmeasured(&mut columns[0]);
        }
        if let Some(vitals) = vitals {
            widgets::caption(
                &mut columns[0],
                tr!(
                    "demography.country_panel_contents.children_per_woman_children_per",
                    children_per_woman =
                        moc_core::i18n::number((vitals.children_per_woman) as f64, 2),
                    life_expectancy = moc_core::i18n::number((vitals.life_expectancy) as f64, 0),
                    median_age = moc_core::i18n::number((vitals.median_age) as f64, 0)
                ),
            );
        }
        // The figures sit near their labels however wide the window is.
        columns[1].set_max_width(380.0);
        columns[2].set_max_width(380.0);
        if change.measured {
            rates(&mut columns[1], change);
            widgets::caption(
                &mut columns[1],
                tr!(
                    "demography.country_panel_contents.natural_increase_natural_increase_year",
                    natural_increase = signed_people(change.natural_increase())
                ),
            );
            sources(&mut columns[2], change);
            if change.flow.exits > 0.0 || change.flow.arrived > 0.0 {
                widgets::caption(
                    &mut columns[2],
                    tr!(
                        "demography.country_panel_contents.u64_came_from_abroad_u642",
                        value1 = format_population(f64::from(change.flow.arrived).round() as u64),
                        value2 = format_population(f64::from(change.flow.exits).round() as u64)
                    ),
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use moc_core::Flow;

    fn change(births: f32, deaths: f32, exits: f32) -> PopulationChange {
        PopulationChange {
            people: 100_000,
            flow: Flow {
                births,
                deaths,
                exits,
                ..Flow::default()
            },
            measured: true,
        }
    }

    #[test]
    fn people_and_percentages_carry_a_sign() {
        assert_eq!(signed_people(1240.4), "+1,240");
        assert_eq!(signed_people(-30.0), "\u{2212}30");
        assert_eq!(signed_people(0.2), "0");
        assert_eq!(signed_percent(0.424), "+0.42%");
        assert_eq!(signed_percent(-0.1), "\u{2212}0.10%");
        assert_eq!(signed_percent(0.001), "0.00%");
    }

    #[test]
    fn a_people_is_growing_steady_or_shrinking() {
        assert_eq!(verdict(&change(1200.0, 1000.0, 0.0)).0, "growing");
        assert_eq!(verdict(&change(1000.0, 1000.0, 0.0)).0, "steady");
        // Births equal to deaths but people leaving is a shrinking country.
        assert_eq!(verdict(&change(1000.0, 1000.0, 300.0)).0, "shrinking");
    }

    #[test]
    fn the_cards_draw_with_and_without_a_measurement() {
        let ctx = egui::Context::default();
        // The cards use the game's own faces, which the game installs before it draws anything.
        theme::install(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            growth_card(ui, &change(1200.0, 1000.0, 50.0));
            growth_card(
                ui,
                &PopulationChange {
                    people: 5,
                    ..Default::default()
                },
            );
            growth_card(ui, &PopulationChange::default());
            let vitals = VitalSigns {
                children_per_woman: 1.8,
                life_expectancy: 78.5,
                median_age: 38.1,
            };
            detail(ui, &change(1200.0, 1000.0, 50.0), Some(&vitals));
            detail(ui, &PopulationChange::default(), None);
            country_panel_contents(ui, "Testland", &change(1200.0, 1000.0, 50.0), Some(&vitals));
            country_panel_contents(ui, "Testland", &PopulationChange::default(), None);
        });
    }
}
