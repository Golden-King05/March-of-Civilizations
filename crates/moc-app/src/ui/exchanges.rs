//! Stock exchanges: the Market panel's tab for them, the card over the map while one is being placed, and what a
//! province's buildings say of those standing in it.

use moc_core::exchange::EXCHANGE_COST;
use moc_core::{Money, i18n, tr, tr_plural};
use moc_map::ProvinceId;

use super::{Action, kit, theme, widgets};
use crate::exchanges::{ExchangeRow, ShareRow};
use crate::session::GameSession;

/// How much of a company one press buys or sells, in hundredths.
const STEP: u32 = 5;
/// How wide the card over the map is, where there is room.
const CARD_WIDTH: f32 = 300.0;
/// The weeks the graphs can show: a quarter, a year, and all that is kept.
const RANGES: [usize; 3] = [13, 52, moc_core::exchange::HISTORY_WEEKS];

fn money(amount: f64) -> String {
    Money(amount.round() as i64).digits()
}

fn dim(ui: &mut egui::Ui, text: String) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .color(theme::text_dim()),
    );
}

/// The part of a history that the graphs are set to show.
fn shown(history: &[f32], weeks: usize) -> &[f32] {
    &history[history.len().saturating_sub(weeks)..]
}

/// How a figure has moved, from its first value to its last, as a share of the first.
fn moved(values: &[f32]) -> f64 {
    match (values.first(), values.last()) {
        (Some(&first), Some(&last)) if first > 0.0 => f64::from(last) / f64::from(first) - 1.0,
        _ => 0.0,
    }
}

/// A change as text in its colour, with a sign as well as the colour: up, down or neither.
fn change_text(change: f64) -> (egui::Color32, String) {
    let percent = change * 100.0;
    let (colour, sign) = if percent >= 0.05 {
        (theme::good(), "+")
    } else if percent <= -0.05 {
        (theme::danger(), "")
    } else {
        (theme::text_dim(), "")
    };
    (colour, format!("{sign}{}", i18n::percent(percent, 1))) // no-tr: a signed number
}

/// What a point of a graph says under the pointer, `ago` weeks before the newest.
fn readout(value: String, ago: usize) -> String {
    if ago == 0 {
        tr!("economy.exchanges.readout_now", value = value)
    } else {
        tr_plural!("economy.exchanges.readout_ago", ago, value = value)
    }
}

/// A graph of money, with its highest and lowest written on it unless it is a small one.
fn graph(ui: &mut egui::Ui, values: &[f32], height: f32, small: bool, price: bool) {
    let text = move |value: f32| {
        if price {
            i18n::number(f64::from(value), 2)
        } else {
            money(f64::from(value))
        }
    };
    let (rising, _) = change_text(moved(values));
    let colour = if rising == theme::text_dim() {
        theme::accent()
    } else {
        rising
    };
    let marks: Option<&dyn Fn(f32) -> String> = if small { None } else { Some(&text) };
    kit::line_chart(ui, values, height, colour, marks, &|value, ago| {
        readout(text(value), ago)
    });
}

pub fn tab(ui: &mut egui::Ui, session: &GameSession, weeks: &mut usize, actions: &mut Vec<Action>) {
    let list = session.exchange_list();
    ui.add_space(4.0);
    if list.mine {
        let price = Money(EXCHANGE_COST).digits();
        if session.placing_exchange {
            dim(ui, tr!("economy.exchanges.picking"));
            if ui.button(tr!("economy.exchanges.cancel")).clicked() {
                actions.push(Action::CancelPlacing);
            }
        } else if list.affordable {
            if kit::button_primary(ui, &tr!("economy.exchanges.open", price = price))
                .on_hover_text(tr!("economy.exchanges.open_hover"))
                .clicked()
            {
                actions.push(Action::PlaceExchange);
            }
        } else {
            widgets::caption(ui, &tr!("economy.exchanges.cannot_afford", price = price));
        }
        ui.add_space(4.0);
    }
    if list.rows.is_empty() {
        kit::empty_note(ui, &tr!("economy.exchanges.none"));
        return;
    }
    kit::stat_row(
        ui,
        &tr!("economy.exchanges.private"),
        i18n::integer(list.private as i64),
    );
    ui.add_space(4.0);
    if list.history.len() < 2 {
        widgets::caption(ui, &tr!("economy.exchanges.no_graph"));
    } else {
        ui.horizontal_wrapped(|ui| {
            for (range, label) in RANGES.into_iter().zip([
                tr!("economy.exchanges.range_quarter"),
                tr!("economy.exchanges.range_year"),
                tr!("economy.exchanges.range_five"),
            ]) {
                if kit::chip(ui, &label, *weeks == range).clicked() {
                    *weeks = range;
                }
            }
        });
    }
    ui.add_space(4.0);
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("economy exchanges")
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if list.history.len() >= 2 {
                let values = shown(&list.history, *weeks);
                let worth = f64::from(list.history.last().copied().unwrap_or(0.0));
                kit::kpi(
                    ui,
                    &tr!("economy.exchanges.all_worth"),
                    tr!("economy.exchanges.worth_now", worth = money(worth)),
                    theme::text(),
                );
                let (colour, change) = change_text(moved(values));
                ui.label(
                    egui::RichText::new(tr!("economy.exchanges.over_range", change = change))
                        .size(12.0)
                        .color(colour),
                );
                graph(ui, values, 110.0, false, false);
                ui.add_space(6.0);
            }
            for (index, row) in list.rows.iter().enumerate() {
                exchange(ui, row, index == 0, list.mine, *weeks, actions);
                ui.add_space(3.0);
            }
        });
}

fn exchange(
    ui: &mut egui::Ui,
    row: &ExchangeRow,
    first: bool,
    mine: bool,
    weeks: usize,
    actions: &mut Vec<Action>,
) {
    egui::CollapsingHeader::new(egui::RichText::new(&row.name).font(theme::strong(15.0)))
        .id_salt(("exchange", row.id))
        .default_open(first)
        .show(ui, |ui| {
            dim(
                ui,
                tr_plural!(
                    "economy.exchanges.summary",
                    row.companies.len() + row.waiting,
                    place = row.place.clone(),
                    worth = money(row.worth)
                ),
            );
            graph(ui, shown(&row.history, weeks), 70.0, false, false);
            if row.waiting > 0 {
                kit::empty_note(ui, &tr_plural!("economy.exchanges.waiting", row.waiting));
            } else if row.companies.is_empty() {
                kit::empty_note(ui, &tr!("economy.exchanges.empty"));
            }
            for company in &row.companies {
                card(ui, company, mine, weeks, actions);
                ui.add_space(3.0);
            }
        });
}

fn card(
    ui: &mut egui::Ui,
    company: &ShareRow,
    mine: bool,
    weeks: usize,
    actions: &mut Vec<Action>,
) {
    kit::framed(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&company.name).font(theme::strong(14.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (colour, change) = change_text(company.change);
                ui.label(egui::RichText::new(change).color(colour));
                ui.label(egui::RichText::new(i18n::number(company.price, 2)).strong()); // no-tr: a number
            });
        });
        graph(ui, shown(&company.history, weeks), 34.0, true, true);
        dim(
            ui,
            tr!(
                "economy.exchanges.worth_and_yield",
                lines = company.lines.clone(),
                worth = money(company.worth),
                yields = i18n::percent(company.yields * 100.0, 1)
            ),
        );
        dim(
            ui,
            tr!(
                "economy.exchanges.holders",
                state = i18n::percent(company.state * 100.0, 0),
                households = i18n::percent(company.households * 100.0, 0)
            ),
        );
        if let Some(owner) = &company.controller {
            dim(
                ui,
                tr!("economy.exchanges.controlled_by", name = owner.clone()),
            );
        }
        if mine {
            ui.horizontal(|ui| {
                let buy = ui
                    .add_enabled(
                        company.can_buy,
                        egui::Button::new(tr!("economy.exchanges.buy", percent = STEP)),
                    )
                    .on_hover_text(tr!("economy.exchanges.buy_hover"))
                    .on_disabled_hover_text(if company.at_most {
                        tr!("session.shares.most")
                    } else {
                        tr!("session.shares.money")
                    });
                if buy.clicked() {
                    actions.push(Action::TradeShares(company.id, STEP, true));
                }
                let sell = ui
                    .add_enabled(
                        company.can_sell,
                        egui::Button::new(tr!("economy.exchanges.sell", percent = STEP)),
                    )
                    .on_hover_text(tr!("economy.exchanges.sell_hover"))
                    .on_disabled_hover_text(tr!("session.shares.none_held"));
                if sell.clicked() {
                    actions.push(Action::TradeShares(company.id, STEP, false));
                }
            });
        }
    });
}

/// The card at the top of the free map while the place for a new exchange is picked.
pub fn map_card(
    ctx: &egui::Context,
    session: &GameSession,
    free: egui::Rect,
    actions: &mut Vec<Action>,
) {
    if !session.placing_exchange {
        return;
    }
    let width = CARD_WIDTH.min(free.width() - 24.0).max(200.0);
    egui::Area::new(egui::Id::new("exchange place card"))
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(free.right_top() + egui::vec2(-12.0, 12.0))
        .movable(false)
        .show(ctx, |ui| {
            kit::panel_frame()
                .corner_radius(theme::rounding())
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.label(
                        egui::RichText::new(tr!("economy.exchanges.card_title"))
                            .font(theme::display(20.0))
                            .color(theme::text()),
                    );
                    ui.label(
                        egui::RichText::new(tr!(
                            "economy.exchanges.card_how",
                            price = Money(EXCHANGE_COST).digits()
                        ))
                        .size(13.0)
                        .color(theme::text_dim()),
                    );
                    ui.add_space(4.0);
                    if ui.button(tr!("economy.exchanges.cancel")).clicked() {
                        actions.push(Action::CancelPlacing);
                    }
                });
        });
}

/// What a province's buildings say of the exchanges standing in it.
pub fn province_card(ui: &mut egui::Ui, session: &GameSession, province: ProvinceId) {
    let names = session.exchanges_at(province);
    if names.is_empty() {
        return;
    }
    kit::section(ui, &tr!("buildings.exchanges.title"), |ui| {
        for name in &names {
            ui.label(egui::RichText::new(name).font(theme::strong(14.0)));
        }
        widgets::caption(ui, &tr!("buildings.exchanges.note"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exchange_screens_draw_and_ask_for_nothing_unasked() {
        let mut session = crate::ui::canals::tests::session_with_a_canal();
        let states = moc_core::CountryTag::new("USA").unwrap();
        let wheat = session.catalogue().id_of("wheat").unwrap();
        let plot = moc_core::Plot {
            state: 1,
            province: 1,
            owner: states,
        };
        let catalogue = session.catalogue.clone();
        let state = &mut session.state;
        state.player = Some(states);
        state.industry.place(plot, moc_core::Building::Field, 900);
        state
            .industry
            .assign(plot, moc_core::Building::Field, wheat, 900);
        state.seed_companies(&catalogue);
        state.countries.get_mut(&states).unwrap().treasury = Money(10 * EXCHANGE_COST);

        let catalogue = session.catalogue.clone();
        let exchange = session
            .state
            .found_exchange(states, 1, 1, Some(&catalogue))
            .unwrap();
        let company = session
            .state
            .companies
            .of_country(states)
            .next()
            .unwrap()
            .id;
        session.state.companies.list(company, exchange);
        assert_eq!(session.exchange_list().rows[0].waiting, 1);
        session.state.days_elapsed = moc_core::exchange::FIRST_PRICING_DAY;
        session.state.run_exchanges(&catalogue);
        assert_eq!(session.exchange_list().rows[0].companies.len(), 1);
        // A few more weeks, so that there is something to draw graphs of.
        for _ in 0..4 {
            session.state.run_exchanges(&catalogue);
        }
        let list = session.exchange_list();
        assert_eq!(list.history.len(), list.rows[0].history.len());
        assert!(list.rows[0].companies[0].history.len() > 1);
        // The government buys into it, and can sell again.
        assert_eq!(session.trade_shares(company, 5, true), None);
        assert!(session.exchange_list().rows[0].companies[0].can_sell);
        assert_eq!(session.trade_shares(company, 100, false), None);
        assert!(session.trade_shares(company, 5, false).is_some());
        session.start_placing_exchange();
        assert!(session.placing_exchange && session.is_placing());
        for tab_index in [3, 4] {
            let mut bar = super::super::commandbar::CommandBar::default();
            bar.economy.tab = tab_index;
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let mut actions = Vec::new();
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    super::super::economy::panel(ui, &session, &mut bar, &mut actions);
                    map_card(ui.ctx(), &session, ui.max_rect(), &mut actions);
                    province_card(ui, &session, ProvinceId(1));
                });
            }
            assert!(actions.is_empty());
        }
    }
}
