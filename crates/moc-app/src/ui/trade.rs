//! The Trade screen (with its tariffs): what the country brings in and sends out, and what the world market is asking.
//!
//! It opens down the left under Market. From the top: how much of the country's trade capacity is spoken for, a form
//! to put a new order in, the orders the country has (each with what it earned or lost against buying and selling at
//! home, so the good deals and the bad ones can be told apart), and the world market's prices.

use moc_core::economy::GoodId;
use moc_core::tr;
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
    /// The ban being drafted: which way, the good and the country (`None` is every country).
    pub ban_direction: TradeDirection,
    pub ban_good: Option<GoodId>,
    pub ban_partner: Option<CountryTag>,
    pub ban_filter: String,
    /// The toll being drafted on a canal.
    pub canal: super::canals::Draft,
    /// The tab: 0 orders, 1 tariffs, 2 canals, 3 the world market.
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
            ban_direction: TradeDirection::Import,
            ban_good: None,
            ban_partner: None,
            ban_filter: String::new(),
            canal: super::canals::Draft::default(),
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
                &tr!("trade.panel.trade"),
                Some(&tr!("trade.panel.what_comes_goes_out_duties")),
            );
            let Some(tag) = session.state.player else {
                kit::empty_note(ui, &tr!("trade.panel.take_charge_country_trade_it"));
                return;
            };
            kit::tabs(
                ui,
                &mut bar.trade.tab,
                &[
                    &tr!("trade.panel.orders"),
                    &tr!("trade.panel.tariffs"),
                    &tr!("trade.panel.canals"),
                    &tr!("trade.panel.world_market"),
                ],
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
                        2 => super::canals::tab(ui, session, tag, &mut draft.canal, actions),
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
    super::widgets::caption(ui, &tr!("trade.capacity.trade_capacity"));
    let fraction = if total > 0.0 {
        (asked / total).min(1.0)
    } else {
        0.0
    };
    super::widgets::meter(ui, fraction, super::widgets::fill_color(fraction));
    ui.label(
        egui::RichText::new(if total > 0.0 {
            tr!("trade.capacity.used_total_used_last_week", used = moc_core::i18n::number((used) as f64, 0), total = moc_core::i18n::number((total) as f64, 0), asked = moc_core::i18n::number((asked) as f64, 0), value1 = if shipping > 0.0 {
                    tr!("trade.capacity.shipping_between_lands", shipping = moc_core::i18n::number(f64::from(shipping), 0))
                } else {
                    String::new()
                })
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
            egui::RichText::new(tr!(
                "trade.capacity.states_states_with_port",
                states = states.len()
            ))
            .size(12.0)
            .color(theme::text_dim()),
        )
        .show(ui, |ui| {
            for (state, capacity) in states {
                ui.label(
                    egui::RichText::new(tr!(
                        "trade.capacity.state_capacity",
                        state = session.state_name(state),
                        capacity = moc_core::i18n::number((capacity) as f64, 0)
                    ))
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
    super::widgets::caption(ui, &tr!("trade.form.new_trade"));
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.selectable_value(&mut draft.direction, TradeDirection::Import, tr!("trade.form.import"));
                ui.selectable_value(&mut draft.direction, TradeDirection::Export, tr!("trade.form.export"));
                if draft.direction == TradeDirection::Export {
                    draft.partner = None;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr!("trade.form.good"));
                let chosen = draft
                    .good
                    .and_then(|good| catalogue.get(good))
                    .map_or(tr!("trade.form.choose_good"), |good| good.name.clone());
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
                                    || catalogue.is_local(good.id)
                                    || !good.name.to_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                ui.selectable_value(&mut draft.good, Some(good.id), &good.name);
                            }
                        });
                    });
                ui.label(tr!("trade.form.week"));
                ui.add(
                    egui::DragValue::new(&mut draft.amount)
                        .range(1.0..=100_000.0)
                        .speed(0.5),
                );
            });
            ui.horizontal(|ui| {
                ui.label(if draft.direction == TradeDirection::Import {
                    tr!("trade.form.from")
                } else {
                    tr!("trade.form.to")
                });
                let name = match draft.partner {
                    None => tr!("trade.form.world_market"),
                    Some(other) => session
                        .state
                        .country(other)
                        .map_or(other.to_string(), |country| country.name.clone()),
                };
                if draft.direction == TradeDirection::Export {
                    ui.label(egui::RichText::new(tr!("trade.form.world_market_2")).color(theme::text()));
                } else {
                    egui::ComboBox::from_id_salt("trade partner")
                        .selected_text(name)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.partner, None, tr!("trade.form.world_market_3"));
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
                    None => tr!("trade.form.home_at_home_nobody_has", home = moc_core::i18n::number((home) as f64, 2)),
                };
                ui.label(
                    egui::RichText::new(note)
                        .size(12.0)
                        .color(theme::text_dim())
                        .italics(),
                );
            }
            ui.add_enabled_ui(draft.good.is_some(), |ui| {
                if ui.button(tr!("trade.form.put_trade")).clicked()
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
    super::widgets::caption(ui, &tr!("trade.orders.your_trades"));
    let all: Vec<_> = session.state.trades.of(tag).collect();
    if all.is_empty() {
        ui.label(
            egui::RichText::new(tr!("trade.orders.none_yet_import_pays_going"))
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
            egui::RichText::new(tr!(
                "trade.summary.through_treasury",
                cash = moc_core::i18n::signed(f64::from(cash), 0)
            ))
            .size(12.0)
            .color(theme::text()),
        );
        ui.label(
            egui::RichText::new(tr!(
                "trade.summary.against_home",
                net = moc_core::i18n::signed(f64::from(net), 0)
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
            TradePartner::World => tr!("trade.orders.world_market"),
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
                        egui::RichText::new(if trade.direction == TradeDirection::Import {
                            tr!("trade.orders.import_from", name = name, partner = partner)
                        } else {
                            tr!("trade.orders.export_to", name = name, partner = partner)
                        })
                        .size(13.0)
                        .color(theme::text())
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr!("trade.orders.cancel")).clicked() {
                            actions.push(Action::SetTradeAmount(trade.id, 0.0));
                        }
                        let mut amount = trade.amount;
                        if ui
                            .add(
                                egui::DragValue::new(&mut amount)
                                    .range(1.0..=100_000.0)
                                    .speed(0.5)
                                    .suffix(tr!("trade.orders.week")),
                            )
                            .changed()
                        {
                            actions.push(Action::SetTradeAmount(trade.id, amount));
                        }
                    });
                });
                let delivered = trade.last.delivered;
                let line = if delivered > 0.0 {
                    tr!(
                        "trade.row.moved_last_week",
                        delivered = moc_core::i18n::number(f64::from(delivered), 0),
                        price = moc_core::i18n::number(f64::from(trade.last.price), 2),
                        domestic = moc_core::i18n::number(f64::from(trade.last.domestic), 2),
                        profit = moc_core::i18n::signed(f64::from(profit), 0)
                    )
                } else {
                    tr!("trade.row.nothing_moved")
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
                let bans = &session.state.tariffs.bans;
                if bans.shuts(tag, trade.direction, trade.good)
                    || matches!(trade.partner, TradePartner::Country(seller)
                        if bans.stops(seller, tag, trade.good))
                {
                    ui.label(
                        egui::RichText::new(tr!("trade.row.banned"))
                            .size(12.0)
                            .color(theme::warn()),
                    );
                }
                // How far the goods had to go: it is what decides how many ships they take.
                if delivered > 0.0 && trade.last.load > 0.0 {
                    let load = moc_core::i18n::number(f64::from(trade.last.load), 2);
                    let voyage = if trade.last.toll > 0.0 {
                        tr!(
                            "trade.row.voyage_with_toll",
                            load = load,
                            toll = moc_core::i18n::number(f64::from(trade.last.toll), 1)
                        )
                    } else {
                        tr!("trade.row.voyage", load = load)
                    };
                    super::widgets::caption(ui, voyage);
                }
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
    super::widgets::caption(ui, &tr!("trade.tariffs.heading"));
    let name_of = |good: Option<GoodId>| {
        good.and_then(|good| catalogue.get(good)).map_or_else(
            || tr!("trade.tariffs.everything_lower"),
            |good| good.name.to_lowercase(),
        )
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
        egui::RichText::new(tr!("trade.tariffs.tariff_makes_what_comes_dearer"))
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
    );
    ui.label(
        egui::RichText::new(tr!(
            "trade.tariffs.raised_last_week_raised",
            raised = moc_core::i18n::number((raised) as f64, 0)
        ))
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
                tr!("trade.tariffs.nothing_other_members_bloc", bloc = bloc)
            });
        ui.label(
            egui::RichText::new(tr!(
                "trade.tariffs.by_law_primary_primary_goods",
                primary = moc_core::i18n::number((schedule.primary * 100.0) as f64, 1),
                manufactured = moc_core::i18n::number((schedule.manufactured * 100.0) as f64, 1),
                bloc = bloc
            ))
            .size(12.0)
            .color(theme::text()),
        );
    }
    let mine: Vec<_> = session.state.tariffs.of(tag).copied().collect();
    for tariff in &mine {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!(
                    "trade.tariffs.rate_good_from_country_name",
                    rate = moc_core::i18n::number((tariff.rate * 100.0) as f64, 0),
                    good = name_of(tariff.good),
                    country_name = tariff
                        .on
                        .map_or_else(|| tr!("trade.tariffs.everywhere_lower"), country_name),
                    value1 = if tariff.statutory {
                        tr!("trade.tariffs.law_suffix")
                    } else {
                        String::new()
                    }
                ))
                .size(13.0)
                .color(theme::text()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr!("trade.tariffs.lift")).clicked() {
                    actions.push(Action::LiftTariff(tariff.id));
                }
            });
        });
    }
    for tariff in session.state.tariffs.against(tag) {
        ui.label(
            egui::RichText::new(tr!(
                "trade.tariffs.by_charges_rate_your_good",
                value1 = country_name(tariff.by),
                rate = moc_core::i18n::number((tariff.rate * 100.0) as f64, 0),
                good = name_of(tariff.good)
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
                ui.label(tr!("trade.tariffs.on"));
                let chosen = name_of(draft.tariff_good);
                egui::ComboBox::from_id_salt("tariff good")
                    .selected_text(chosen)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut draft.tariff_good,
                            None,
                            tr!("trade.tariffs.everything"),
                        );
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
                                        || catalogue.is_local(good.id)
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
                ui.label(tr!("trade.tariffs.from"));
                let chosen = draft
                    .tariff_on
                    .map_or(tr!("trade.tariffs.everywhere_global"), country_name);
                egui::ComboBox::from_id_salt("tariff country")
                    .selected_text(chosen)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut draft.tariff_on,
                            None,
                            tr!("trade.tariffs.everywhere_global_2"),
                        );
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
                ui.label(tr!("trade.tariffs.price"));
                ui.add(
                    egui::DragValue::new(&mut draft.tariff_percent)
                        .range(1.0..=300.0)
                        .suffix("%")
                        .speed(0.5),
                );
            });
            if draft.tariff_on.is_some() {
                ui.label(
                    egui::RichText::new(tr!("trade.tariffs.aimed_at_one_country_it"))
                        .size(12.0)
                        .color(theme::warn())
                        .italics(),
                );
            }
            if ui.button(tr!("trade.tariffs.charge_it")).clicked() {
                actions.push(Action::SetTariff(
                    draft.tariff_good,
                    draft.tariff_on,
                    draft.tariff_percent / 100.0,
                ));
            }
        });
    bans(ui, session, tag, draft, actions);
}

/// What the country will not let in or out, what others will not trade with it, and a form for a new ban.
fn bans(
    ui: &mut egui::Ui,
    session: &GameSession,
    tag: CountryTag,
    draft: &mut Draft,
    actions: &mut Vec<Action>,
) {
    let catalogue = session.catalogue();
    let good_name = |good: GoodId| {
        catalogue
            .get(good)
            .map_or_else(|| "?".to_owned(), |good| good.name.to_lowercase())
    };
    let country_name = |other: CountryTag| {
        session
            .state
            .country(other)
            .map_or(other.to_string(), |country| country.name.clone())
    };
    ui.add_space(8.0);
    super::widgets::caption(ui, &tr!("trade.bans.heading"));
    ui.label(
        egui::RichText::new(tr!("trade.bans.what_a_ban_is"))
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
    );
    let book = &session.state.tariffs.bans;
    if book.of(tag).next().is_none() {
        super::kit::empty_note(ui, &tr!("trade.bans.none"));
    }
    for ban in book.of(tag) {
        let good = good_name(ban.good);
        let text = match (ban.direction, ban.partner) {
            (TradeDirection::Import, Some(partner)) => tr!(
                "trade.bans.no_imports",
                good = good,
                country = country_name(partner)
            ),
            (TradeDirection::Import, None) => tr!("trade.bans.no_imports_anywhere", good = good),
            (TradeDirection::Export, Some(partner)) => tr!(
                "trade.bans.no_exports",
                good = good,
                country = country_name(partner)
            ),
            (TradeDirection::Export, None) => tr!("trade.bans.no_exports_anywhere", good = good),
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(text).size(13.0).color(theme::text()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr!("trade.tariffs.lift")).clicked() {
                    actions.push(Action::LiftBan(ban.id));
                }
            });
        });
    }
    for ban in book.against(tag) {
        let good = good_name(ban.good);
        let country = country_name(ban.by);
        let text = match ban.direction {
            TradeDirection::Export => {
                tr!("trade.bans.will_not_sell", good = good, country = country)
            }
            TradeDirection::Import => {
                tr!("trade.bans.will_not_buy", good = good, country = country)
            }
        };
        ui.label(egui::RichText::new(text).size(12.0).color(theme::danger()));
    }
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(theme::rounding())
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for direction in [TradeDirection::Import, TradeDirection::Export] {
                    ui.selectable_value(&mut draft.ban_direction, direction, direction.name());
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr!("trade.bans.good"));
                let chosen = draft.ban_good.map_or_else(
                    || tr!("trade.bans.choose_a_good"),
                    |good| {
                        catalogue
                            .get(good)
                            .map_or_else(|| "?".to_owned(), |good| good.name.clone())
                    },
                );
                egui::ComboBox::from_id_salt("ban good")
                    .selected_text(chosen)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.ban_filter)
                                .hint_text(tr!("trade.canals.search"))
                                .desired_width(170.0),
                        );
                        let needle = draft.ban_filter.to_lowercase();
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .show(ui, |ui| {
                                for good in catalogue.goods() {
                                    if !good.is_traded()
                                        || catalogue.is_hidden(good.id)
                                        || catalogue.is_local(good.id)
                                        || !good.name.to_lowercase().contains(&needle)
                                    {
                                        continue;
                                    }
                                    ui.selectable_value(
                                        &mut draft.ban_good,
                                        Some(good.id),
                                        &good.name,
                                    );
                                }
                            });
                    });
            });
            ui.horizontal(|ui| {
                ui.label(tr!("trade.bans.with"));
                let chosen = draft
                    .ban_partner
                    .map_or_else(|| tr!("trade.canals.every_country"), country_name);
                egui::ComboBox::from_id_salt("ban country")
                    .selected_text(chosen)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut draft.ban_partner,
                            None,
                            tr!("trade.canals.every_country"),
                        );
                        for (other, country) in &session.state.countries {
                            if *other != tag {
                                ui.selectable_value(
                                    &mut draft.ban_partner,
                                    Some(*other),
                                    &country.name,
                                );
                            }
                        }
                    });
            });
            if draft.ban_partner.is_some() {
                ui.label(
                    egui::RichText::new(tr!("trade.bans.aimed_at_one_costs"))
                        .size(12.0)
                        .color(theme::warn())
                        .italics(),
                );
            }
            ui.add_enabled_ui(draft.ban_good.is_some(), |ui| {
                if super::kit::button_danger(ui, &tr!("trade.bans.ban_it")).clicked()
                    && let Some(good) = draft.ban_good
                {
                    actions.push(Action::SetBan {
                        direction: draft.ban_direction,
                        good,
                        partner: draft.ban_partner,
                    });
                }
            });
        });
}

/// The world market's prices, the busiest goods first.
fn world(ui: &mut egui::Ui, session: &GameSession) {
    let catalogue = session.catalogue();
    super::widgets::caption(ui, &tr!("trade.world.world_market"));
    let mut quotes: Vec<_> = session.state.world_market.quotes().collect();
    if quotes.is_empty() {
        ui.label(
            egui::RichText::new(tr!("trade.world.nothing_has_been_traded_it"))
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
                    egui::RichText::new(tr!(
                        "trade.world.offered_wanted_out",
                        offered = moc_core::i18n::number((quote.offered) as f64, 0),
                        wanted = moc_core::i18n::number((quote.wanted) as f64, 0)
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
    super::widgets::caption(ui, &tr!("trade.lands.separated_lands"));
    ui.label(
        egui::RichText::new(tr!("trade.lands.what_part_country_that_does"))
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
                    if report.home {
                        tr!("trade.lands.home")
                    } else {
                        String::new()
                    }
                ))
                .size(13.0)
                .color(theme::text()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if report.home {
                    ui.label(
                        egui::RichText::new(tr!(
                            "trade.lands.port_capacity_need_carried_rest",
                            port = moc_core::i18n::number((report.port) as f64, 0),
                            need = moc_core::i18n::number((report.need) as f64, 0)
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
                        egui::RichText::new(tr!(
                            "trade.lands.served_served_needs_need_port",
                            served = moc_core::i18n::number((report.served * 100.0) as f64, 0),
                            need = moc_core::i18n::number((report.need) as f64, 0),
                            port = moc_core::i18n::number((report.port) as f64, 0)
                        ))
                        .size(12.0)
                        .color(colour),
                    );
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moc_core::CountryTag;

    #[test]
    fn the_bans_draw_both_ways_and_ask_for_nothing() {
        let mut session = super::super::canals::tests::session_with_a_canal();
        let (egypt, states) = (
            CountryTag::new("EGY").unwrap(),
            CountryTag::new("USA").unwrap(),
        );
        let wheat = session.catalogue().id_of("wheat").unwrap();
        session
            .set_ban(TradeDirection::Import, wheat, None)
            .unwrap();
        session
            .set_ban(TradeDirection::Export, wheat, Some(states))
            .unwrap();
        session
            .state
            .set_ban(states, TradeDirection::Export, wheat, Some(egypt))
            .unwrap();
        assert_eq!(session.state.tariffs.bans.of(egypt).count(), 2);
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut draft = Draft {
            ban_good: Some(wheat),
            ban_partner: Some(states),
            ..Draft::default()
        };
        let mut actions = Vec::new();
        for _ in 0..2 {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                tariffs(ui, &session, egypt, &mut draft, &mut actions);
            });
        }
        assert!(actions.is_empty());
    }
}
