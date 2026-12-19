//! The Trade screen (with its tariffs): what the country brings in and sends out, and what the world market is asking.
//!
//! It opens down the left under Market. From the top: how much of the country's trade capacity is spoken for, a form
//! to put a new order in, the orders the country has (each with what it earned or lost against buying and selling at
//! home, so the good deals and the bad ones can be told apart), and the world market's prices.

use moc_core::economy::GoodId;
use moc_core::{CountryTag, TradeDirection, TradePartner};

use super::commandbar::{CommandBar, MARKET_PANEL_WIDTH};
use super::icons::Icon;
use super::{Action, kit, theme};
use crate::session::GameSession;

/// An order being drafted.
#[derive(Debug, Clone)]
pub struct Draft {
    pub direction: TradeDirection,
    pub good: Option<GoodId>,
    pub amount: f32,
    /// `None` for the world market.
    pub partner: Option<CountryTag>,
    /// What has been typed to narrow the list of goods.
    pub filter: String,
    /// The tariff being drafted: the good (`None` is every good), the country it falls on (`None` is everybody) and
    /// the percentage of the price.
    pub tariff_good: Option<GoodId>,
    pub tariff_on: Option<CountryTag>,
    pub tariff_percent: f32,
    pub tariff_filter: String,
    /// The tab: 0 orders, 1 tariffs, 2 the world market.
    pub tab: usize,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            direction: TradeDirection::Import,
            good: None,
            amount: 10.0,
            partner: None,
            filter: String::new(),
            tariff_good: None,
            tariff_on: None,
            tariff_percent: 20.0,
            tariff_filter: String::new(),
            tab: 0,
        }
    }
}

pub fn panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    let mut closed = false;
    egui::Panel::left("trade panel")
        .exact_size(MARKET_PANEL_WIDTH + 80.0)
        .frame(kit::panel_frame())
        .show(ui, |ui| {
            closed = kit::panel_header(
                ui,
                Some(Icon::Trade),
                "Trade",
                Some("What comes in and goes out, the duties on it, and what the world is asking"),
            );
            let Some(tag) = session.state.player else {
                kit::empty_note(ui, "Take charge of a country to trade for it.");
                return;
            };
            kit::tabs(
                ui,
                &mut bar.trade.tab,
                &["Orders", "Tariffs", "World market"],
            );
            ui.add_space(4.0);
            let draft = &mut bar.trade;
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("trade", draft.tab))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match draft.tab {
                        0 => {
                            capacity(ui, session, tag);
                            lands(ui, session, tag);
                            ui.add_space(10.0);
                            form(ui, session, tag, draft, actions);
                            ui.add_space(10.0);
                            orders(ui, session, tag, actions);
                        }
                        1 => tariffs(ui, session, tag, draft, actions),
                        _ => world(ui, session),
                    }
                });
        });
    if closed {
        bar.close();
    }
}

/// How much of the pool the orders use, and where the ports are.
fn capacity(ui: &mut egui::Ui, session: &GameSession, tag: CountryTag) {
    let total = session
        .state
        .country(tag)
        .map_or(0.0, |country| country.market.trade_capacity_free());
    let shipping = session
        .state
        .country(tag)
        .map_or(0.0, |country| country.market.shipping_used());
    let asked: f32 = session.state.trades.of(tag).map(|trade| trade.amount).sum();
    let used: f32 = session
        .state
        .trades
        .of(tag)
        .map(|trade| trade.last.delivered)
        .sum();
    super::widgets::caption(ui, "TRADE CAPACITY");
    let fraction = if total > 0.0 {
        (asked / total).min(1.0)
    } else {
        0.0
    };
    super::widgets::meter(ui, fraction, super::widgets::fill_color(fraction));
    ui.label(
        egui::RichText::new(if total > 0.0 {
            format!(
                "{used:.0} of {total:.0} used last week \u{b7} {asked:.0} asked for. Imports and exports share it: \
                 every unit either way uses one.{}",
                if shipping > 0.0 {
                    format!(" {shipping:.0} more is spent carrying goods between your separated lands.")
                } else {
                    String::new()
                }
            )
        } else {
            "None. A country needs a port to trade: it makes trade capacity from ships, and a province needs a coast \
             to have one."
                .to_owned()
        })
        .size(12.0)
        .color(theme::text_dim())
        .italics(),
    );
    let states = session.trade_capacity_by_state(tag);
    if states.len() > 1 || (states.len() == 1 && total > 0.0) {
        let mut states = states;
        states.sort_by(|a, b| b.1.total_cmp(&a.1));
        egui::CollapsingHeader::new(
            egui::RichText::new(format!("{} states with a port", states.len()))
                .size(12.0)
                .color(theme::text_dim()),
        )
        .show(ui, |ui| {
            for (state, capacity) in states {
                ui.label(
                    egui::RichText::new(format!("{}: {capacity:.0}", session.state_name(state)))
                        .size(12.0)
                        .color(theme::text()),
                );
            }
        });
    }
}

/// The form for a new order.
fn form(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    let catalogue = session.catalogue();
    super::widgets::caption(ui, "NEW TRADE");
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.selectable_value(&mut draft.direction, TradeDirection::Import, "Import");
                ui.selectable_value(&mut draft.direction, TradeDirection::Export, "Export");
                if draft.direction == TradeDirection::Export {
                    draft.partner = None;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Good");
                let chosen = draft
                    .good
                    .and_then(|good| catalogue.get(good))
                    .map_or("Choose a good".to_owned(), |good| good.name.clone());
                egui::ComboBox::from_id_salt("trade good")
                    .selected_text(chosen)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.filter)
                                .hint_text("search\u{2026}")
                                .desired_width(170.0),
                        );
                        let needle = draft.filter.to_lowercase();
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for good in catalogue.goods() {
                                if !good.is_traded()
                                    || catalogue.is_hidden(good.id)
                                    || !good.name.to_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                ui.selectable_value(&mut draft.good, Some(good.id), &good.name);
                            }
                        });
                    });
                ui.label("a week");
                ui.add(
                    egui::DragValue::new(&mut draft.amount)
                        .range(1.0..=100_000.0)
                        .speed(0.5),
                );
            });
            ui.horizontal(|ui| {
                ui.label(if draft.direction == TradeDirection::Import {
                    "From"
                } else {
                    "To"
                });
                let name = match draft.partner {
                    None => "The world market".to_owned(),
                    Some(other) => session
                        .state
                        .country(other)
                        .map_or(other.to_string(), |country| country.name.clone()),
                };
                if draft.direction == TradeDirection::Export {
                    ui.label(egui::RichText::new("The world market").color(theme::text()));
                } else {
                    egui::ComboBox::from_id_salt("trade partner")
                        .selected_text(name)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.partner, None, "The world market");
                            for (other, country) in &session.state.countries {
                                if *other != tag {
                                    ui.selectable_value(
                                        &mut draft.partner,
                                        Some(*other),
                                        &country.name,
                                    );
                                }
                            }
                        });
                }
            });
            // What it would be worth, before it is put in.
            if let Some(good) = draft.good {
                let home = session
                    .state
                    .country(tag)
                    .map_or(0.0, |country| country.market.quote(good).price);
                let abroad = match draft.partner {
                    None => session.state.world_market.price(good),
                    Some(other) => session
                        .state
                        .country(other)
                        .map(|country| country.market.quote(good).price)
                        .filter(|price| *price > 0.0),
                };
                let note = match abroad {
                    Some(abroad) => {
                        let per_unit = if draft.direction == TradeDirection::Import {
                            home - abroad
                        } else {
                            abroad - home
                        };
                        format!(
                            "{abroad:.2} abroad against {home:.2} at home: {per_unit:+.2} a unit, {:+.0} a week at \
                             this amount",
                            per_unit * draft.amount
                        )
                    }
                    None => format!("{home:.2} at home; nobody has priced it abroad yet"),
                };
                ui.label(
                    egui::RichText::new(note)
                        .size(12.0)
                        .color(theme::text_dim())
                        .italics(),
                );
            }
            ui.add_enabled_ui(draft.good.is_some(), |ui| {
                if ui.button("Put the trade in").clicked()
                    && let Some(good) = draft.good
                {
                    actions.push(Action::AddTrade(
                        draft.direction,
                        good,
                        draft.amount,
                        draft
                            .partner
                            .map_or(TradePartner::World, TradePartner::Country),
                    ));
                }
            });
        });
}

/// The country's orders, each with what it made or lost.
fn orders(ui: &mut egui::Ui, session: &GameSession, tag: CountryTag, actions: &mut Vec<Action>) {
    let catalogue = session.catalogue();
    super::widgets::caption(ui, "YOUR TRADES");
    let all: Vec<_> = session.state.trades.of(tag).collect();
    if all.is_empty() {
        ui.label(
            egui::RichText::new(
                "None yet. An import pays the going price every week for as many units as you ask for; an export \
                 sells what your market makes at the world price.",
            )
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
        );
        return;
    }
    let net: f32 = all.iter().map(|trade| trade.profit()).sum();
    let cash: f32 = all.iter().map(|trade| trade.cash()).sum();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{cash:+.0} GSC a week through the treasury"))
                .size(12.0)
                .color(theme::text()),
        );
        ui.label(
            egui::RichText::new(format!(
                "\u{b7} {net:+.0} against buying and selling at home"
            ))
            .size(12.0)
            .color(if net >= 0.0 {
                theme::accent()
            } else {
                theme::danger()
            }),
        );
    });
    for trade in all {
        let name = catalogue
            .get(trade.good)
            .map_or("?", |good| good.name.as_str());
        let partner = match trade.partner {
            TradePartner::World => "the world market".to_owned(),
            TradePartner::Country(other) => session
                .state
                .country(other)
                .map_or(other.to_string(), |country| country.name.clone()),
        };
        let profit = trade.profit();
        egui::Frame::new()
            .fill(theme::panel_raised())
            .stroke(egui::Stroke::new(1.0, theme::border()))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {name} {} {partner}",
                            trade.direction.name(),
                            if trade.direction == TradeDirection::Import {
                                "from"
                            } else {
                                "to"
                            }
                        ))
                        .size(13.0)
                        .color(theme::text())
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            actions.push(Action::SetTradeAmount(trade.id, 0.0));
                        }
                        let mut amount = trade.amount;
                        if ui
                            .add(
                                egui::DragValue::new(&mut amount)
                                    .range(1.0..=100_000.0)
                                    .speed(0.5)
                                    .suffix(" a week"),
                            )
                            .changed()
                        {
                            actions.push(Action::SetTradeAmount(trade.id, amount));
                        }
                    });
                });
                let delivered = trade.last.delivered;
                let line = if delivered > 0.0 {
                    format!(
                        "{delivered:.0} moved last week at {:.2} a unit, worth {:.2} at home: {profit:+.0}",
                        trade.last.price, trade.last.domestic
                    )
                } else {
                    "Nothing has moved yet: it is waiting on capacity, or on something to buy or sell."
                        .to_owned()
                };
                ui.label(
                    egui::RichText::new(line)
                        .size(12.0)
                        .color(if delivered <= 0.0 {
                            theme::text_dim()
                        } else if profit >= 0.0 {
                            theme::accent()
                        } else {
                            theme::danger()
                        }),
                );
            });
    }
}

/// The country's tariffs, the ones that fall on it, and a form for a new one.
fn tariffs(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    let catalogue = session.catalogue();
    super::widgets::caption(ui, "TARIFFS");
    let name_of = |good: Option<GoodId>| {
        good.and_then(|good| catalogue.get(good))
            .map_or("everything".to_owned(), |good| good.name.to_lowercase())
    };
    let country_name = |other: CountryTag| {
        session
            .state
            .country(other)
            .map_or(other.to_string(), |country| country.name.clone())
    };
    let raised = session
        .state
        .country(tag)
        .map_or(0.0, |country| country.market.duties());
    ui.label(
        egui::RichText::new(
            "A tariff makes what comes in dearer by a share of its price. Less of it gets in, if it would no longer \
             undercut the price at home, and the treasury has the duty on what does. It protects your own makers, \
             and costs your people the dearer goods.",
        )
        .size(12.0)
        .color(theme::text_dim())
        .italics(),
    );
    ui.label(
        egui::RichText::new(format!("Raised last week: {raised:.0}"))
            .size(12.0)
            .color(theme::text()),
    );
    // What the country charges by law, and who it trades freely with.
    if let Some(schedule) = session.state.tariffs.schedule_of(tag) {
        let bloc = session
            .state
            .tariffs
            .bloc_of(tag)
            .map_or(String::new(), |bloc| {
                format!(" Nothing on the other members of the {bloc}.")
            });
        ui.label(
            egui::RichText::new(format!(
                "By law: {:.1}% on primary goods (food, raw materials, fuels, metals) and {:.1}% on manufactured ones.{bloc}",
                schedule.primary * 100.0,
                schedule.manufactured * 100.0
            ))
            .size(12.0)
            .color(theme::text()),
        );
    }
    let mine: Vec<_> = session.state.tariffs.of(tag).copied().collect();
    for tariff in &mine {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{:.0}% on {} from {}{}",
                    tariff.rate * 100.0,
                    name_of(tariff.good),
                    tariff.on.map_or("everywhere".to_owned(), country_name),
                    if tariff.statutory { " (law)" } else { "" }
                ))
                .size(13.0)
                .color(theme::text()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Lift").clicked() {
                    actions.push(Action::LiftTariff(tariff.id));
                }
            });
        });
    }
    for tariff in session.state.tariffs.against(tag) {
        ui.label(
            egui::RichText::new(format!(
                "{} charges {:.0}% on your {}",
                country_name(tariff.by),
                tariff.rate * 100.0,
                name_of(tariff.good)
            ))
            .size(12.0)
            .color(theme::danger()),
        );
    }
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label("On");
                let chosen = name_of(draft.tariff_good);
                egui::ComboBox::from_id_salt("tariff good")
                    .selected_text(chosen)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut draft.tariff_good, None, "Everything");
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.tariff_filter)
                                .hint_text("search\u{2026}")
                                .desired_width(170.0),
                        );
                        let needle = draft.tariff_filter.to_lowercase();
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for good in catalogue.goods() {
                                    if !good.is_traded()
                                        || catalogue.is_hidden(good.id)
                                        || !good.name.to_lowercase().contains(&needle)
                                    {
                                        continue;
                                    }
                                    ui.selectable_value(
                                        &mut draft.tariff_good,
                                        Some(good.id),
                                        &good.name,
                                    );
                                }
                            });
                    });
            });
            ui.horizontal(|ui| {
                ui.label("From");
                let chosen = draft
                    .tariff_on
                    .map_or("Everywhere (global)".to_owned(), country_name);
                egui::ComboBox::from_id_salt("tariff country")
                    .selected_text(chosen)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut draft.tariff_on, None, "Everywhere (global)");
                        for (other, country) in &session.state.countries {
                            if *other != tag {
                                ui.selectable_value(
                                    &mut draft.tariff_on,
                                    Some(*other),
                                    &country.name,
                                );
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Of the price");
                ui.add(
                    egui::DragValue::new(&mut draft.tariff_percent)
                        .range(1.0..=300.0)
                        .suffix("%")
                        .speed(0.5),
                );
            });
            if draft.tariff_on.is_some() {
                ui.label(
                    egui::RichText::new(
                        "Aimed at one country, it sours what that country thinks of you.",
                    )
                    .size(12.0)
                    .color(theme::warn())
                    .italics(),
                );
            }
            if ui.button("Charge it").clicked() {
                actions.push(Action::SetTariff(
                    draft.tariff_good,
                    draft.tariff_on,
                    draft.tariff_percent / 100.0,
                ));
            }
        });
}

/// The world market's prices, the busiest goods first.
fn world(ui: &mut egui::Ui, session: &GameSession) {
    let catalogue = session.catalogue();
    super::widgets::caption(ui, "THE WORLD MARKET");
    let mut quotes: Vec<_> = session.state.world_market.quotes().collect();
    if quotes.is_empty() {
        ui.label(
            egui::RichText::new(
                "Nothing has been traded on it yet. Nobody lives there and nobody consumes anything: it is a price \
                 for each good, set by what is put in against what is taken out.",
            )
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
        );
        return;
    }
    quotes.sort_by(|a, b| (b.1.offered + b.1.wanted).total_cmp(&(a.1.offered + a.1.wanted)));
    for (good, quote) in quotes.into_iter().take(40) {
        let name = catalogue.get(good).map_or("?", |good| good.name.as_str());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(name).size(13.0).color(theme::text()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Above where it began, there is not enough of it; below, too much.
                let colour = if quote.price > quote.anchor * 1.05 {
                    theme::danger()
                } else if quote.price < quote.anchor * 0.95 {
                    theme::accent()
                } else {
                    theme::text()
                };
                ui.label(
                    egui::RichText::new(format!("{:.2}", quote.price))
                        .size(12.0)
                        .color(colour),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{:.0} in / {:.0} out",
                        quote.offered, quote.wanted
                    ))
                    .size(11.0)
                    .color(theme::text_dim()),
                );
            });
        });
    }
}

/// The parts of the country the sea divides, if there are any, and whether its ports can carry what they need.
fn lands(ui: &mut egui::Ui, session: &GameSession, tag: CountryTag) {
    let Some(reports) = session.state.lands.get(&tag) else {
        return;
    };
    ui.add_space(10.0);
    super::widgets::caption(ui, "SEPARATED LANDS");
    ui.label(
        egui::RichText::new(
            "What a part of the country that does not touch the rest makes beyond what it uses has to be carried out, \
             and what it lacks carried in. That takes trade capacity: its own ports, and the home ports, which are \
             shared. What cannot be carried is lost, or goes without.",
        )
        .size(12.0)
        .color(theme::text_dim())
        .italics(),
    );
    for report in reports {
        let place = session.land_name(report);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{place}{}",
                    if report.home { " (home)" } else { "" }
                ))
                .size(13.0)
                .color(theme::text()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if report.home {
                    ui.label(
                        egui::RichText::new(format!(
                            "{:.0} capacity \u{b7} {:.0} carried for the rest",
                            report.port, report.need
                        ))
                        .size(12.0)
                        .color(theme::text_dim()),
                    );
                } else {
                    let colour = if report.need <= 0.0 || report.served >= 0.999 {
                        theme::accent()
                    } else if report.served > 0.0 {
                        theme::warn()
                    } else {
                        theme::danger()
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{:.0}% served \u{b7} needs {:.0} \u{b7} {:.0} capacity",
                            report.served * 100.0,
                            report.need,
                            report.port
                        ))
                        .size(12.0)
                        .color(colour),
                    );
                }
            });
        });
    }
}
