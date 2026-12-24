//! The Canals tab of the Trade screen: what each canal charges and who passes it, and, for its holder, the tolls.
//!
//! A holder sets one toll for everybody and then exceptions for a country, a good, or a good of a country; the
//! narrowest one that fits a cargo is the one it pays (`docs/shipping.md`).

use moc_core::economy::GoodId;
use moc_core::shipping::{Passage, Toll, TollRule, best_flat_rate};
use moc_core::{CountryTag, i18n, tr};

use super::{Action, kit, theme};
use crate::session::GameSession;

/// What a toll being drafted is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Price,
    Share,
    Closed,
}

/// A toll being drafted.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    /// The country picked to be shut out of a canal, by canal.
    pub bar: Option<(String, CountryTag)>,
    /// The canal whose toll is being changed.
    pub editing: Option<String>,
    /// Whether the form sets a price, a share of the gain, or shuts the way.
    pub kind: Kind,
    pub price: f32,
    pub percent: f32,
    /// `None` for every country.
    pub country: Option<CountryTag>,
    /// `None` for every good.
    pub good: Option<GoodId>,
}

/// One canal as it stood last week.
struct Line<'a> {
    key: &'a str,
    name: &'a str,
    holder: CountryTag,
    through: f32,
    round: f32,
    takings: f32,
}

/// An amount of money that may be a small part of one.
fn money(amount: f32) -> String {
    let decimals = match amount.abs() {
        a if a == 0.0 || a >= 100.0 => 0,
        a if a >= 1.0 => 2,
        a if a >= 0.01 => 3,
        _ => 4,
    };
    i18n::number(f64::from(amount), decimals)
}

fn describe(toll: Toll) -> String {
    match toll {
        Toll::Flat(price) if price <= 0.0 => tr!("trade.canals.free"),
        Toll::Flat(price) => tr!("trade.canals.price_a_unit", price = money(price)),
        Toll::Barred => tr!("trade.canals.barred"),
        Toll::Share(share) => tr!(
            "trade.canals.share_of_the_gain",
            percent = i18n::number(f64::from(share * 100.0), 0)
        ),
    }
}

fn country_name(session: &GameSession, tag: CountryTag) -> String {
    session
        .state
        .country(tag)
        .map_or_else(|| tag.to_string(), |country| country.name.clone())
}

/// Whom and what a toll is for, as one phrase.
fn scope(session: &GameSession, country: Option<CountryTag>, good: Option<GoodId>) -> String {
    let good = good.and_then(|good| session.catalogue().get(good));
    match (country, good) {
        (Some(country), Some(good)) => tr!(
            "trade.canals.scope_good_of_country",
            good = good.name.clone(),
            country = country_name(session, country)
        ),
        (Some(country), None) => tr!(
            "trade.canals.scope_country",
            country = country_name(session, country)
        ),
        (None, Some(good)) => tr!("trade.canals.scope_good", good = good.name.clone()),
        (None, None) => tr!("trade.canals.scope_everyone"),
    }
}

/// Last week's canals, the player's own first and then the busiest.
fn lines<'a>(session: &'a GameSession, tag: CountryTag) -> Vec<Line<'a>> {
    let Some(sea) = session.state.sea.as_deref() else {
        return Vec::new();
    };
    let mut lines: Vec<Line<'a>> = sea
        .canals()
        .iter()
        .zip(session.state.canal_holders().iter().copied())
        .filter_map(|(canal, holder)| {
            let mut line = Line {
                key: &canal.key,
                name: &canal.name,
                holder: holder?,
                through: 0.0,
                round: 0.0,
                takings: 0.0,
            };
            for passage in passages(session, &canal.key) {
                if passage.used {
                    line.through += passage.units;
                    line.takings += passage.units * passage.paid;
                } else {
                    line.round += passage.units;
                }
            }
            Some(line)
        })
        .collect();
    lines.sort_by(|a, b| {
        (b.holder == tag)
            .cmp(&(a.holder == tag))
            .then(b.through.total_cmp(&a.through))
            .then(a.name.cmp(b.name))
    });
    lines
}

fn passages<'a>(session: &'a GameSession, key: &'a str) -> impl Iterator<Item = &'a Passage> {
    session
        .state
        .canal_passages
        .iter()
        .filter(move |passage| passage.canal == key)
}

pub fn tab(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    ui.label(
        egui::RichText::new(tr!("trade.canals.what_a_toll_is"))
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
    );
    let digs = session.my_digs();
    if !digs.is_empty() {
        kit::section(ui, &tr!("trade.canals.being_dug"), |ui| {
            super::canal_dig::dig_list(ui, &digs, actions);
        });
    }
    let lines = lines(session, tag);
    if lines.is_empty() {
        kit::empty_note(ui, &tr!("trade.canals.there_are_none"));
        return;
    }
    for line in &lines {
        ui.add_space(6.0);
        let mine = line.holder == tag;
        kit::card(ui, mine, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(line.name)
                        .font(theme::strong(15.0))
                        .color(theme::text()),
                );
                if mine {
                    kit::pill(ui, &tr!("trade.canals.yours"), theme::accent());
                }
            });
            card_body(ui, session, tag, line, draft, actions);
        });
    }
}

fn card_body(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    line: &Line<'_>,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    let tolls = &session.state.canal_tolls;
    let standard = tolls.standard(line.key);
    let units = |amount: f32| {
        let decimals = if amount > 0.0 && amount < 10.0 { 1 } else { 0 };
        i18n::number(f64::from(amount), decimals)
    };
    let mine = line.holder == tag;
    if !mine {
        kit::stat_row(
            ui,
            &tr!("trade.canals.held_by"),
            country_name(session, line.holder),
        );
    }
    kit::stat_row(
        ui,
        &tr!("trade.canals.toll"),
        standard.map_or_else(|| tr!("trade.canals.not_set_yet"), describe),
    );
    kit::stat_row(
        ui,
        &tr!("trade.canals.passed_last_week"),
        units(line.through),
    );
    if line.round > 0.0 {
        kit::stat_row_in(
            ui,
            &tr!("trade.canals.went_the_long_way"),
            units(line.round),
            theme::warn(),
        );
    }
    if mine {
        kit::stat_row(ui, &tr!("trade.canals.tolls_taken"), money(line.takings));
    }
    if mine
        && session
            .state
            .canal_history
            .iter()
            .any(|following| following.canal == line.key)
    {
        ui.label(
            egui::RichText::new(tr!("trade.canals.follows_the_going_rate"))
                .size(12.0)
                .color(theme::text_dim()),
        );
    }
    // The exceptions: all of them for the holder, those that touch the player for anyone else.
    let exceptions: Vec<_> = tolls
        .of(line.key)
        .filter(|rule| rule.country.is_some() || rule.good.is_some())
        .filter(|rule| mine || rule.country.is_none_or(|country| country == tag))
        // The holder's shut-out countries have their own list below.
        .filter(|rule| !(mine && shut_out(rule)))
        .collect();
    for rule in &exceptions {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!(
                    "trade.canals.exception",
                    scope = scope(session, rule.country, rule.good),
                    toll = describe(rule.toll)
                ))
                .size(13.0)
                .color(theme::text()),
            );
            if mine {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr!("trade.canals.remove")).clicked() {
                        actions.push(Action::SetCanalToll {
                            canal: line.key.to_owned(),
                            country: rule.country,
                            good: rule.good,
                            toll: None,
                        });
                    }
                });
            }
        });
    }
    if !mine {
        return;
    }
    // What last week's cargoes of others would have borne, to judge a price by.
    let others = passages(session, line.key)
        .filter(|passage| passage.exporter != tag || passage.importer != tag);
    if let Some(best) = best_flat_rate(others) {
        ui.label(
            egui::RichText::new(tr!("trade.canals.best_price", price = money(best)))
                .size(12.0)
                .color(theme::text_dim()),
        );
    }
    barred_countries(ui, session, tag, line.key, draft, actions);
    let open = draft.editing.as_deref() == Some(line.key);
    let label = if open {
        tr!("trade.canals.close")
    } else {
        tr!("trade.canals.change_the_toll")
    };
    if ui.button(label).clicked() {
        if open {
            draft.editing = None;
        } else {
            draft.editing = Some(line.key.to_owned());
            draft.country = None;
            draft.good = None;
            (draft.kind, draft.price, draft.percent) = match standard {
                Some(Toll::Share(share)) => (Kind::Share, 0.0, share * 100.0),
                Some(Toll::Flat(price)) => (Kind::Price, price, 10.0),
                Some(Toll::Barred) => (Kind::Closed, 0.0, 10.0),
                None => (Kind::Price, 0.0, 10.0),
            };
        }
    }
    if open {
        form(ui, session, tag, line.key, draft, actions);
    }
}

/// Whether a rule shuts one country out altogether.
fn shut_out(rule: &TollRule) -> bool {
    rule.country.is_some() && rule.good.is_none() && rule.toll == Toll::Barred
}

/// The countries the holder has shut out of a canal, and the choice of another.
fn barred_countries(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    canal: &str,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    ui.add_space(4.0);
    super::widgets::caption(ui, &tr!("trade.canals.shut_out_heading"));
    let barred: Vec<CountryTag> = session
        .state
        .canal_tolls
        .of(canal)
        .filter(|rule| shut_out(rule))
        .filter_map(|rule| rule.country)
        .collect();
    for country in &barred {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(country_name(session, *country))
                    .size(13.0)
                    .color(theme::danger()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr!("trade.canals.let_back_in")).clicked() {
                    actions.push(Action::SetCanalToll {
                        canal: canal.to_owned(),
                        country: Some(*country),
                        good: None,
                        toll: None,
                    });
                }
            });
        });
    }
    let picked = draft
        .bar
        .as_ref()
        .filter(|(on, country)| on == canal && !barred.contains(country))
        .map(|(_, country)| *country);
    ui.horizontal_wrapped(|ui| {
        let chosen = picked.map_or_else(
            || tr!("trade.canals.choose_a_country"),
            |country| country_name(session, country),
        );
        let countries = session
            .state
            .countries
            .iter()
            .filter(|(other, _)| **other != tag && !barred.contains(other))
            .map(|(other, country)| (*other, country.name.as_str()));
        if let Some(other) = kit::search_combo(
            ui,
            ("canal shut out", canal),
            chosen,
            picked,
            None,
            countries,
        ) {
            draft.bar = Some((canal.to_owned(), other));
        }
        ui.add_enabled_ui(picked.is_some(), |ui| {
            if kit::button_danger(ui, &tr!("trade.canals.bar_country")).clicked()
                && let Some(country) = picked
            {
                actions.push(Action::SetCanalToll {
                    canal: canal.to_owned(),
                    country: Some(country),
                    good: None,
                    toll: Some(Toll::Barred),
                });
            }
        });
    });
    if picked.is_some() {
        ui.label(
            egui::RichText::new(tr!("trade.canals.closing_to_one_costs"))
                .size(12.0)
                .color(theme::warn())
                .italics(),
        );
    }
}

fn form(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    canal: &str,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut draft.kind, Kind::Price, tr!("trade.canals.kind_price"));
        ui.selectable_value(&mut draft.kind, Kind::Share, tr!("trade.canals.kind_share"));
        ui.selectable_value(
            &mut draft.kind,
            Kind::Closed,
            tr!("trade.canals.kind_closed"),
        );
    });
    ui.horizontal(|ui| match draft.kind {
        Kind::Share => {
            ui.label(tr!("trade.canals.percent_of_the_gain"));
            ui.add(
                egui::DragValue::new(&mut draft.percent)
                    .range(0.0..=100.0)
                    .suffix("%")
                    .speed(0.5),
            );
        }
        Kind::Price => {
            ui.label(tr!("trade.canals.price_of_a_unit"));
            // A step that suits the size of the price: a hundredth of it, and no finer than a ten-thousandth.
            let step = f64::from(draft.price / 100.0).max(0.0001);
            ui.add(
                egui::DragValue::new(&mut draft.price)
                    .range(0.0..=100_000.0)
                    .max_decimals(4)
                    .speed(step),
            );
        }
        Kind::Closed => {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(tr!("trade.canals.closed_note"))
                        .size(12.0)
                        .color(theme::text_dim()),
                )
                .wrap(),
            );
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr!("trade.canals.for_country"));
        let chosen = draft.country.map_or_else(
            || tr!("trade.canals.every_country"),
            |country| country_name(session, country),
        );
        let countries = session
            .state
            .countries
            .iter()
            .filter(|(other, _)| **other != tag)
            .map(|(other, country)| (Some(*other), country.name.as_str()));
        if let Some(country) = kit::search_combo(
            ui,
            "canal toll country",
            chosen,
            Some(draft.country),
            Some((None, tr!("trade.canals.every_country"))),
            countries,
        ) {
            draft.country = country;
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr!("trade.canals.for_good"));
        let catalogue = session.catalogue();
        let chosen = draft
            .good
            .and_then(|good| catalogue.get(good))
            .map_or_else(|| tr!("trade.canals.every_good"), |good| good.name.clone());
        if let Some(good) = kit::search_combo(
            ui,
            "canal toll good",
            chosen,
            Some(draft.good),
            Some((None, tr!("trade.canals.every_good"))),
            super::trade::traded_goods(catalogue).map(|(good, name)| (Some(good), name)),
        ) {
            draft.good = good;
        }
    });
    let set = if draft.kind == Kind::Closed {
        if draft.country.is_some() {
            ui.label(
                egui::RichText::new(tr!("trade.canals.closing_to_one_costs"))
                    .size(12.0)
                    .color(theme::warn())
                    .italics(),
            );
        }
        kit::button_danger(ui, &tr!("trade.canals.bar_it"))
    } else {
        kit::button_primary(ui, &tr!("trade.canals.set_this_toll"))
    };
    if set.clicked() {
        actions.push(Action::SetCanalToll {
            canal: canal.to_owned(),
            country: draft.country,
            good: draft.good,
            toll: Some(match draft.kind {
                Kind::Price => Toll::Flat(draft.price),
                Kind::Share => Toll::Share(draft.percent / 100.0),
                Kind::Closed => Toll::Barred,
            }),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;

    fn tag(text: &str) -> CountryTag {
        CountryTag::new(text).unwrap()
    }

    /// A campaign with one canal of Egypt's, a cargo through it and a toll of its own for the United States.
    pub(crate) fn session_with_a_canal() -> GameSession {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalogue = moc_core::Catalogue::load(&assets).unwrap();
        let world = Arc::new(crate::world::WorldMap {
            geometry: moc_geo::MapGeometry::default(),
            feature_tags: Vec::new(),
            countries: std::collections::BTreeMap::new(),
            provinces: None,
            border_twins: std::collections::HashMap::new(),
            border_owner: Vec::new(),
            water: None,
        });
        let mut session = GameSession::start(
            moc_core::ScenarioId::ModernDay2016,
            None,
            false,
            true,
            world,
            Arc::new(moc_core::TechTree::default()),
            Arc::new(catalogue),
            Arc::new(moc_core::Cultures::default()),
            &moc_core::StartingLevels::default(),
            (100, 100),
        );
        let (egypt, states) = (tag("EGY"), tag("USA"));
        let state = &mut session.state;
        state.insert_country(moc_core::Country::new(egypt, "Egypt"));
        state.insert_country(moc_core::Country::new(states, "United States"));
        let text = "canal,suez,160,0,1\ndist,0,-1\ndist,1\n";
        let sea = moc_core::shipping::SeaRoutes::parse(
            text,
            |_| None,
            |_| Some(("Suez Canal".to_owned(), vec![(0, 1)])),
        )
        .unwrap();
        state.sea = Some(Arc::new(sea));
        state.province_owners = vec![Some(egypt)];
        let plot = moc_core::Plot {
            state: 0,
            province: 0,
            owner: egypt,
        };
        let subtype = session.catalogue.id_of("ship_canal").unwrap();
        let wheat = session.catalogue.id_of("wheat").unwrap();
        let state = &mut session.state;
        state.industry.place(plot, moc_core::Building::Canal, 1);
        state
            .industry
            .assign(plot, moc_core::Building::Canal, subtype, 1);
        state.canal_passages = vec![Passage {
            canal: "suez".to_owned(),
            exporter: states,
            importer: egypt,
            good: wheat,
            units: 40.0,
            worth: 0.2,
            paid: 0.1,
            used: true,
        }];
        state.player = Some(egypt);
        session
            .set_canal_toll("suez", None, None, Some(Toll::Flat(0.1)))
            .unwrap();
        session
            .set_canal_toll("suez", Some(states), Some(wheat), Some(Toll::Share(0.25)))
            .unwrap();
        session
    }

    fn draw(session: &GameSession, draft: &mut Draft) -> Vec<Action> {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut actions = Vec::new();
        for _ in 0..2 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                tab(
                    ui,
                    session,
                    session.state.player.unwrap(),
                    draft,
                    &mut actions,
                );
            });
        }
        actions
    }

    #[test]
    fn the_canals_draw_for_their_holder_and_for_others_and_ask_for_nothing() {
        let mut session = session_with_a_canal();
        let found = lines(&session, tag("EGY"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].through, 40.0);
        assert!((found[0].takings - 4.0).abs() < 1e-4);
        let mut draft = Draft {
            editing: Some("suez".to_owned()),
            ..Draft::default()
        };
        assert!(draw(&session, &mut draft).is_empty());
        session.state.player = Some(tag("USA"));
        assert!(draw(&session, &mut Draft::default()).is_empty());
    }

    #[test]
    fn only_the_holder_changes_a_toll() {
        let mut session = session_with_a_canal();
        session.state.player = Some(tag("USA"));
        let refused = session.set_canal_toll("suez", None, None, Some(Toll::Flat(0.0)));
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(
            session.state.canal_tolls.standard("suez"),
            Some(Toll::Flat(0.1))
        );
        session.state.player = Some(tag("EGY"));
        // Taking away the toll for everybody makes the canal free, not unset.
        session.set_canal_toll("suez", None, None, None).unwrap();
        assert_eq!(
            session.state.canal_tolls.standard("suez"),
            Some(Toll::Flat(0.0))
        );
    }

    #[test]
    fn a_canal_with_no_sea_to_join_says_so() {
        let mut session = session_with_a_canal();
        session.state.sea = None;
        assert!(lines(&session, tag("EGY")).is_empty());
        assert!(draw(&session, &mut Draft::default()).is_empty());
    }

    #[test]
    fn shutting_a_canal_to_a_country_shows_on_the_card() {
        let mut session = session_with_a_canal();
        let states = tag("USA");
        session
            .set_canal_toll("suez", Some(states), None, Some(Toll::Barred))
            .unwrap();
        assert_eq!(describe(Toll::Barred), "Not let through");
        let mut draft = Draft {
            editing: Some("suez".to_owned()),
            kind: Kind::Closed,
            country: Some(states),
            ..Draft::default()
        };
        assert!(draw(&session, &mut draft).is_empty());
    }

    #[test]
    fn a_shut_out_country_is_listed_on_the_holders_card() {
        let mut session = session_with_a_canal();
        let states = tag("USA");
        session
            .set_canal_toll("suez", Some(states), None, Some(Toll::Barred))
            .unwrap();
        assert!(session.state.canal_tolls.of("suez").any(shut_out));
        let mut draft = Draft {
            bar: Some(("suez".to_owned(), states)),
            ..Draft::default()
        };
        assert!(draw(&session, &mut draft).is_empty());
        session
            .set_canal_toll("suez", Some(states), None, None)
            .unwrap();
        assert!(!session.state.canal_tolls.of("suez").any(shut_out));
    }

    #[test]
    fn a_starting_toll_follows_the_cost_of_sailing_until_the_holder_sets_one() {
        let mut session = session_with_a_canal();
        session.state.canal_history = vec![moc_core::shipping::HistoricToll {
            canal: "suez".to_owned(),
            year: 2016,
            share_of_voyage: 0.3,
        }];
        let price = |session: &GameSession| match session.state.canal_tolls.standard("suez") {
            Some(Toll::Flat(price)) => price,
            other => panic!("{other:?}"),
        };
        session.state.index_canal_tolls(0.25);
        assert!((price(&session) - 0.15).abs() < 1e-6);
        session.state.index_canal_tolls(0.5);
        assert!((price(&session) - 0.3).abs() < 1e-6);
        session
            .set_canal_toll("suez", None, None, Some(Toll::Flat(1.0)))
            .unwrap();
        session.state.index_canal_tolls(0.25);
        assert!((price(&session) - 1.0).abs() < 1e-6);
    }
}
