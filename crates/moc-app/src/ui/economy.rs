//! The economy panel: what the country makes and wants, who is eating, and where the money goes.
//!
//! One panel with tabs, because they answer questions a player asks about the same thing — how is my
//! country doing — and used to be a wall of small print:
//!
//! - **Goods**: every good, what was made, what was wanted and the price, in columns that line up, with a
//!   search and a switch that hides the goods nobody is making or wanting.
//! - **People**: how well they ate, what each income tier earns, and how far through school they are.
//! - **Budget**: what came into the treasury last week, from what, what went out, and the taxes the
//!   government sets.
//! - **Companies**: who owns the country's farms, mines and works, and how each company is doing.

use moc_core::construction::Allotment;
use moc_core::tr;
use moc_core::{Good, Market};

use super::commandbar::{CommandBar, MARKET_PANEL_WIDTH};
use super::icons::Icon;
use super::{Action, kit, theme, widgets};
use crate::session::GameSession;

/// What the panel remembers between frames.
#[derive(Debug, Clone)]
pub struct EconomyState {
    /// The tab: 0 goods, 1 people, [`BUDGET_TAB`], 3 companies.
    pub tab: usize,
    /// What has been typed into the company search.
    pub company_search: String,
    /// What has been typed into the goods search.
    pub search: String,
    /// Whether the goods list leaves out those nobody makes or wants.
    pub only_active: bool,
    /// How many weeks the share graphs show.
    pub share_weeks: usize,
}

impl Default for EconomyState {
    fn default() -> Self {
        Self {
            tab: 0,
            search: String::new(),
            company_search: String::new(),
            only_active: true,
            share_weeks: 52,
        }
    }
}

const ROW_HEIGHT: f32 = 25.0;
const PRICE_WIDTH: f32 = 70.0;
const FLOW_WIDTH: f32 = 64.0;

/// The panel, down the left beside the rail.
pub fn panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    bar: &mut CommandBar,
    actions: &mut Vec<Action>,
) {
    let mut closed = false;
    egui::Panel::left("market panel")
        .exact_size(MARKET_PANEL_WIDTH)
        .frame(kit::panel_frame())
        .show(ui, |ui| {
            let market = session.market();
            let running = market.is_some_and(Market::has_run);
            closed = kit::panel_header(
                ui,
                Some(Icon::Economy),
                &tr!("economy.panel.economy"),
                Some(&if running {
                    tr!("economy.panel.week_just_closed_what_prices")
                } else {
                    tr!("economy.panel.no_week_has_closed_yet")
                }),
            );
            let state = &mut bar.economy;
            kit::tabs(
                ui,
                &mut state.tab,
                &[
                    &tr!("economy.panel.goods"),
                    &tr!("economy.panel.people"),
                    &tr!("economy.panel.budget"),
                    &tr!("economy.panel.companies"),
                    &tr!("economy.panel.exchanges"),
                ],
            );
            ui.add_space(4.0);
            match state.tab {
                0 => goods_tab(ui, session, state, market),
                1 => people_tab(ui, session, market),
                2 => budget_tab(ui, session, actions),
                3 => companies_tab(ui, session, state),
                _ => super::exchanges::tab(ui, session, &mut state.share_weeks, actions),
            }
        });
    if closed {
        bar.close();
    }
}

// ---------------------------------------------------------------- goods

fn goods_tab(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut EconomyState,
    market: Option<&Market>,
) {
    let catalogue = session.catalogue();
    let running = market.is_some_and(Market::has_run);

    // How the goods are getting about: hauling that depots do not do is what makes delivery dear.
    if running && let Some(market) = market {
        let served = market.freight_served(catalogue);
        let colour = if served >= 0.9 {
            theme::good()
        } else if served >= 0.5 {
            theme::warn()
        } else {
            theme::danger()
        };
        kit::stat_row_in(
            ui,
            &tr!("economy.goods_tab.hauled_by_depots"),
            moc_core::i18n::percent(f64::from(served) * 100.0, 0),
            colour,
        );
        if served < 0.9 {
            ui.label(
                egui::RichText::new(tr!("economy.goods_tab.rest_carried_by_hand"))
                    .size(12.0)
                    .color(theme::text_dim()),
            );
        }
        ui.add_space(4.0);
    }

    // Anything that could not pay for its inputs is the first thing a player needs told, because the symptom
    // is simply nothing coming out and the cause is invisible otherwise.
    if let Some(market) = market {
        let idle = market.idle();
        if !idle.is_empty() {
            let buildings: u32 = idle.iter().map(|idled| idled.count).sum();
            egui::CollapsingHeader::new(
                egui::RichText::new(tr!(
                    "economy.goods_tab.buildings_buildings_are_idle_because",
                    buildings = buildings
                ))
                .font(theme::strong(13.0))
                .color(theme::danger()),
            )
            .id_salt("idle work")
            .default_open(false)
            .show(ui, |ui| {
                for idled in idle {
                    let product = catalogue
                        .get(idled.product)
                        .map_or_else(|| tr!("economy.something"), |good| good.name.clone());
                    ui.label(
                        egui::RichText::new(tr!(
                            "economy.goods_tab.idled_building_making_product",
                            idled = idled.count,
                            building = idled.building.name(),
                            product = product
                        ))
                        .size(12.5)
                        .color(theme::text_dim()),
                    );
                }
            });
        }
    }

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .hint_text(tr!("economy.goods_tab.search_goods"))
                .desired_width(190.0),
        );
        if running {
            ui.checkbox(
                &mut state.only_active,
                tr!("economy.goods_tab.only_goods_play"),
            )
            .on_hover_text(tr!("economy.goods_tab.leave_out_goods_nobody_making"));
        }
    });
    ui.add_space(2.0);

    let width = ui.available_width() - 14.0;
    column_heads(ui, width, running);

    let query = state.search.trim().to_lowercase();
    let only_active = running && state.only_active;
    // Grouped by kind, in the order the kinds first appear: the goods that expanded goods adds come after the
    // rest of the catalogue and belong beside the ones they came from.
    let mut kinds: Vec<&str> = Vec::new();
    for good in catalogue.goods() {
        if !kinds.contains(&good.category.as_str()) {
            kinds.push(&good.category);
        }
    }
    let mut shown: Vec<&Good> = catalogue
        .goods()
        .iter()
        // Education and the ways of making electricity are not sold: they name what a school or a power
        // plant is set to. A good that was split into others (meat, when there is beef and pork) is not sold
        // either.
        .filter(|good| good.is_traded() && !catalogue.is_hidden(good.id))
        .filter(|good| query.is_empty() || good.name.to_lowercase().contains(&query))
        .filter(|good| {
            !only_active
                || market.is_some_and(|market| {
                    let quote = market.quote(good.id);
                    quote.supply > 0.0 || quote.demand > 0.0
                })
        })
        .collect();
    shown.sort_by_key(|good| {
        kinds
            .iter()
            .position(|kind| *kind == good.category)
            .unwrap_or(usize::MAX)
    });

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if shown.is_empty() {
                ui.add_space(8.0);
                kit::empty_note(
                    ui,
                    &if only_active && query.is_empty() {
                        tr!("economy.goods_tab.nothing_being_made_or_wanted")
                    } else {
                        tr!("economy.goods_tab.no_good_by_that_name")
                    },
                );
            }
            let mut category = "";
            let mut band = false;
            for good in shown {
                if good.category != category {
                    category = &good.category;
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            moc_core::i18n::data(
                                &format!("good_category.{}", moc_core::i18n::slug(category)),
                                category,
                            )
                            .replace('_', " ")
                            .to_uppercase(),
                        )
                        .font(theme::strong(11.5))
                        .color(theme::accent()),
                    );
                    ui.add_space(2.0);
                    band = false;
                }
                band = !band;
                good_row(ui, session, good, market, width, band);
            }
        });
}

/// The labels over the columns.
fn column_heads(ui: &mut egui::Ui, width: f32, running: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
    let painter = ui.painter();
    let font = theme::strong(11.0);
    let dim = theme::text_dim();
    painter.text(
        rect.left_center() + egui::vec2(18.0, 0.0),
        egui::Align2::LEFT_CENTER,
        tr!("economy.column_heads.good"),
        font.clone(),
        dim,
    );
    if running {
        painter.text(
            egui::pos2(
                rect.right() - PRICE_WIDTH - 8.0 - FLOW_WIDTH,
                rect.center().y,
            ),
            egui::Align2::RIGHT_CENTER,
            tr!("economy.column_heads.made"),
            font.clone(),
            dim,
        );
        painter.text(
            egui::pos2(rect.right() - PRICE_WIDTH - 8.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            tr!("economy.column_heads.wanted"),
            font.clone(),
            dim,
        );
        painter.text(
            egui::pos2(rect.right() - 6.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            tr!("economy.column_heads.price"),
            font,
            dim,
        );
    } else {
        painter.text(
            egui::pos2(rect.right() - 6.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            tr!("economy.column_heads.made_by"),
            font,
            dim,
        );
    }
    painter.hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0, theme::border()),
    );
}

/// One good: what the week did to it, or where it would come from.
///
/// Before the first pulse there are no figures worth showing, so the row falls back to naming what
/// produces the good — which is the useful thing to know when deciding what to build.
fn good_row(
    ui: &mut egui::Ui,
    session: &GameSession,
    good: &Good,
    market: Option<&Market>,
    width: f32,
    band: bool,
) {
    let catalogue = session.catalogue();
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), egui::Sense::hover());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(
            rect,
            3.0,
            theme::panel_raised().lerp_to_gamma(theme::accent(), 0.12),
        );
    } else if band {
        painter.rect_filled(rect, 3.0, theme::panel_raised().gamma_multiply(0.55));
    }
    let centre = rect.center().y;
    let body = egui::FontId::new(13.5, egui::FontFamily::Proportional);
    let small = egui::FontId::new(12.5, egui::FontFamily::Proportional);

    match market.filter(|market| market.has_run()) {
        Some(market) => {
            let quote = market.quote(good.id);
            // Coloured against the price of an ordinary building-week, which is the only fixed point the
            // market has: above it the good is scarce here, below it there is more than anyone wants.
            let price_colour = if !quote.traded() {
                theme::text_dim()
            } else if quote.price > moc_core::market::EQUILIBRIUM_PRICE * 1.25 {
                theme::danger()
            } else if quote.price < moc_core::market::EQUILIBRIUM_PRICE * 0.8 {
                theme::good()
            } else {
                theme::text()
            };
            // The dot says at a glance which way the good is short.
            let dot = if quote.supply == 0.0 && quote.demand == 0.0 {
                theme::border()
            } else if quote.supply + 0.05 >= quote.demand {
                theme::good()
            } else {
                theme::danger()
            };
            painter.circle_filled(egui::pos2(rect.left() + 8.0, centre), 3.5, dot);
            let name_room = width - PRICE_WIDTH - FLOW_WIDTH * 2.0 - 30.0;
            painter.text(
                egui::pos2(rect.left() + 18.0, centre),
                egui::Align2::LEFT_CENTER,
                fit(painter, &good.name, &body, name_room),
                body.clone(),
                theme::text(),
            );
            let (made, wanted) = if quote.supply == 0.0 && quote.demand == 0.0 {
                ("\u{2014}".to_owned(), "\u{2014}".to_owned())
            } else {
                (
                    format!("{:.1}", quote.supply),
                    format!("{:.1}", quote.demand),
                )
            };
            painter.text(
                egui::pos2(rect.right() - PRICE_WIDTH - 8.0 - FLOW_WIDTH, centre),
                egui::Align2::RIGHT_CENTER,
                made,
                small.clone(),
                theme::text_dim(),
            );
            painter.text(
                egui::pos2(rect.right() - PRICE_WIDTH - 8.0, centre),
                egui::Align2::RIGHT_CENTER,
                wanted,
                small.clone(),
                theme::text_dim(),
            );
            painter.text(
                egui::pos2(rect.right() - 6.0, centre),
                egui::Align2::RIGHT_CENTER,
                if quote.traded() {
                    format!("{:.2}", quote.price)
                } else {
                    tr!("economy.untraded")
                },
                small,
                price_colour,
            );
            // What it was made from, where that is more than one thing: the pork and the beef in the meat,
            // which sell at one price.
            let made_from = market.sources_of(good.id);
            let mut notes = Vec::new();
            if let Some(places) = places_note(session, market, good.id) {
                notes.push(places);
            }
            if made_from.len() > 1 || quote.unsold > 0.0 {
                notes.push(source_note(catalogue, &made_from, &quote));
            }
            if !notes.is_empty() {
                response.on_hover_text(notes.join("\n\n"));
            }
        }
        None => {
            painter.circle_filled(egui::pos2(rect.left() + 8.0, centre), 3.5, theme::border());
            painter.text(
                egui::pos2(rect.left() + 18.0, centre),
                egui::Align2::LEFT_CENTER,
                fit(painter, &good.name, &body, width * 0.42),
                body,
                theme::text(),
            );
            let sources = sources_of(catalogue, good);
            let note = if !sources.is_empty() {
                let mut listed = sources.clone();
                listed.truncate(3);
                let more = sources.len() - listed.len();
                let mut text = listed.join(", ");
                if more > 0 {
                    text.push_str(&tr!("economy.good_row.more", more = more));
                }
                text
            } else if !good.methods.is_empty() {
                good.methods
                    .iter()
                    .map(|method| method.building.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                tr!("economy.good_row.nothing_yet")
            };
            painter.text(
                egui::pos2(rect.right() - 6.0, centre),
                egui::Align2::RIGHT_CENTER,
                fit(painter, &note, &small, width * 0.5),
                small,
                theme::text_dim(),
            );
        }
    }
}

/// `text` cut short with an ellipsis so that it is no wider than `room`.
fn fit(painter: &egui::Painter, text: &str, font: &egui::FontId, room: f32) -> String {
    let measure = |candidate: &str| {
        painter
            .layout_no_wrap(candidate.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    };
    if measure(text) <= room {
        return text.to_owned();
    }
    let mut kept: Vec<char> = text.chars().collect();
    while !kept.is_empty() {
        kept.pop();
        let candidate: String = kept.iter().collect::<String>() + "\u{2026}";
        if measure(&candidate) <= room {
            return candidate;
        }
    }
    "\u{2026}".to_owned()
}

/// What a good costs in different places, for a tooltip: where it is made, farthest from there, and in the
/// province the player has picked. Nothing to say for a good that costs the same everywhere.
fn places_note(session: &GameSession, market: &Market, good: moc_core::GoodId) -> Option<String> {
    let (low, high) = market.price_range(good)?;
    let money = |price: f32| moc_core::i18n::number(f64::from(price), 2);
    let mut note = tr!(
        "economy.places_note.range",
        low = money(low),
        high = money(high)
    );
    // The province picked on the map, when it is one of the country whose market this is.
    let own = session
        .state
        .player
        .is_none_or(|player| session.selection_owner() == Some(player));
    if let Some(province) = session.selected_province().filter(|_| own)
        && let Some(details) = session.selection_details()
    {
        note.push('\n');
        note.push_str(&tr!(
            "economy.places_note.here",
            province = details.name,
            price = money(market.price_in_province(good, province.0))
        ));
    }
    Some(note)
}

/// What a good was made from last week, for a tooltip: each source and how much it made, and how much
/// was left over because some of the buyers would not take it.
fn source_note(
    catalogue: &moc_core::Catalogue,
    made: &[(moc_core::GoodId, f32)],
    quote: &moc_core::market::Quote,
) -> String {
    let mut lines = vec![tr!(
        "economy.source_note.made_supply_from",
        supply = moc_core::i18n::number((quote.supply) as f64, 1)
    )];
    for (source, amount) in made {
        let name = catalogue
            .get(*source)
            .map_or_else(|| tr!("economy.something"), |good| good.name.clone());
        lines.push(tr!(
            "economy.source_note.name_amount",
            name = name,
            amount = moc_core::i18n::number(*(amount) as f64, 1)
        ));
    }
    if quote.unsold > 0.0 {
        lines.push(tr!(
            "economy.source_note.unsold_could_not_be_sold",
            unsold = moc_core::i18n::number((quote.unsold) as f64, 1)
        ));
    }
    lines.join("\n")
}

/// Everything whose production yields this good, by name.
///
/// Sources rather than buildings, because "wool" is answered far better by "sheep, alpacas, yaks" than by
/// "a pasture".
fn sources_of<'a>(catalogue: &'a moc_core::Catalogue, good: &Good) -> Vec<&'a str> {
    let mut sources: Vec<&str> = Vec::new();
    for source in catalogue.goods() {
        if source.id == good.id {
            continue;
        }
        for method in &source.methods {
            if catalogue
                .outputs_of(source.id, method.building)
                .iter()
                .any(|output| output.good == good.id)
                && !sources.contains(&source.name.as_str())
            {
                sources.push(&source.name);
            }
        }
    }
    sources
}

// --------------------------------------------------------------- people

fn people_tab(ui: &mut egui::Ui, session: &GameSession, market: Option<&Market>) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("economy people")
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let Some(market) = market.filter(|market| market.has_run()) else {
                ui.add_space(8.0);
                kit::empty_note(ui, &tr!("economy.people_tab.nothing_show_until_week_has"));
                return;
            };
            diet(ui, market);
            income(ui, market);
            schooling(ui, market, session.catalogue());
        });
}

/// How well the country ate this week: energy, and which nutrients ran short.
///
/// Hunger here is a measurement, not yet a death toll, so it reads as how many people the week's food would
/// have left hungry.
fn diet(ui: &mut egui::Ui, market: &Market) {
    let nutrition = market.nutrition();
    if !nutrition.measured {
        return;
    }
    kit::section(ui, &tr!("economy.diet.diet"), |ui| {
        let hunger = (1.0 - nutrition.energy).clamp(0.0, 1.0);
        let (text, colour) = if hunger < 0.02 {
            (tr!("economy.diet.fed"), theme::good())
        } else {
            (
                tr!(
                    "economy.diet.hunger_people_go_hungry",
                    hunger = moc_core::i18n::number((hunger * 100.0) as f64, 0)
                ),
                theme::danger(),
            )
        };
        ui.label(
            egui::RichText::new(text)
                .font(theme::display(22.0))
                .color(colour),
        );
        kit::bar(ui, nutrition.energy, colour);
        ui.add_space(2.0);
        let short: Vec<String> = moc_core::economy::Nutrient::ALL
            .iter()
            .filter(|nutrient| nutrition.cover[nutrient.index()] < 0.999)
            .map(|nutrient| {
                format!(
                    "{} {:.0}%",
                    nutrient.name().to_lowercase(),
                    nutrition.cover[nutrient.index()] * 100.0
                )
            })
            .collect();
        if short.is_empty() {
            kit::empty_note(ui, &tr!("economy.diet.every_nutrient_covered"));
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(tr!("economy.diet.short")).color(theme::text_dim()));
                for item in &short {
                    kit::pill(ui, item, theme::danger());
                }
            });
        }
    });
}

/// The country's people by income tier, poorest first.
///
/// Each row is one tier: where it stands at home and in the world (1 to 9, 5 the middle), how many people,
/// what a head earns in a week, and how well that tier ate.
fn income(ui: &mut egui::Ui, market: &Market) {
    let classes = market.classes();
    if classes.is_empty() {
        return;
    }
    let people: u64 = classes.iter().map(|class| class.headcount).sum();
    kit::section(ui, &tr!("economy.income.income_tiers"), |ui| {
        ui.label(
            egui::RichText::new(tr!("economy.income.tier_at_home_tier_world"))
                .size(12.0)
                .italics()
                .color(theme::text_dim()),
        );
        ui.add_space(4.0);
        for class in classes {
            let share = if people == 0 {
                0.0
            } else {
                class.headcount as f64 / people as f64
            };
            let hungry = class.nutrition.hungry();
            kit::card(ui, false, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr!("economy.income.tier_tier", tier = class.tier))
                            .font(theme::strong(14.0))
                            .color(theme::text()),
                    );
                    ui.label(
                        egui::RichText::new(tr!(
                            "economy.income.world_global_tier",
                            global_tier = class.global_tier
                        ))
                        .size(12.5)
                        .color(theme::text_dim()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(tr!(
                                "economy.income.share_people",
                                share = moc_core::i18n::number((share * 100.0) as f64, 0)
                            ))
                            .font(theme::strong(13.0)),
                        );
                    });
                });
                kit::bar(ui, share as f32, theme::accent());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(tr!(
                            "economy.income.income_gsc_week_each",
                            income = moc_core::i18n::number((class.income) as f64, 5)
                        ))
                        .size(12.5)
                        .color(theme::text_dim()),
                    );
                    if hungry >= 0.02 {
                        kit::pill(
                            ui,
                            &tr!(
                                "economy.income.hungry_hungry",
                                hungry = moc_core::i18n::number((hungry * 100.0) as f64, 0)
                            ),
                            theme::danger(),
                        );
                    } else if class.self_sufficient {
                        kit::pill(ui, &tr!("economy.homesteads"), theme::info());
                    }
                });
            });
            ui.add_space(4.0);
        }
    });
}

/// How far through school the country's people are.
fn schooling(ui: &mut egui::Ui, market: &Market, catalogue: &moc_core::Catalogue) {
    if catalogue.education().is_none() {
        return;
    }
    let share = market.education(catalogue);
    let shown: Vec<_> = moc_core::Level::ALL
        .iter()
        .filter(|level| share[level.index()] >= 0.0005)
        .collect();
    if shown.is_empty() {
        return;
    }
    kit::section(ui, &tr!("economy.schooling.schooling"), |ui| {
        for level in shown {
            kit::stat_row(
                ui,
                &level.name(),
                format!("{:.1}%", share[level.index()] * 100.0),
            );
            kit::bar(ui, share[level.index()] as f32, theme::info());
            ui.add_space(2.0);
        }
    });
}

// --------------------------------------------------------------- budget

/// The Budget tab, where the top bar's construction readout goes.
pub(crate) const BUDGET_TAB: usize = 2;

/// A choice of a share or an amount of `labour` a week. Returns what it was changed to.
pub(super) fn allotment_controls(
    ui: &mut egui::Ui,
    current: Allotment,
    labour: f32,
) -> Option<Allotment> {
    let mut changed = None;
    let by_share = matches!(current, Allotment::Share(_));
    ui.horizontal(|ui| {
        if ui
            .selectable_label(by_share, tr!("economy.construction.by_share"))
            .clicked()
            && let Allotment::Amount(amount) = current
        {
            changed = Some(Allotment::Share((amount / labour.max(1.0)).clamp(0.0, 1.0)));
        }
        if ui
            .selectable_label(!by_share, tr!("economy.construction.by_amount"))
            .clicked()
            && let Allotment::Share(share) = current
        {
            changed = Some(Allotment::Amount((share * labour).round()));
        }
        match current {
            Allotment::Share(share) => {
                let mut percent = (share * 100.0).round();
                if ui
                    .add(
                        egui::Slider::new(&mut percent, 0.0..=100.0)
                            .suffix("%")
                            .step_by(1.0),
                    )
                    .changed()
                {
                    changed = Some(Allotment::Share(percent / 100.0));
                }
            }
            Allotment::Amount(amount) => {
                let mut value = amount;
                if ui
                    .add(
                        egui::DragValue::new(&mut value)
                            .range(0.0..=f32::MAX)
                            .speed(1.0)
                            .max_decimals(0),
                    )
                    .changed()
                {
                    changed = Some(Allotment::Amount(value));
                }
                widgets::caption(ui, &tr!("economy.construction.labour_a_week"));
            }
        }
    });
    changed
}

/// How much of the country's construction labour its companies may use.
fn construction_section(ui: &mut egui::Ui, session: &GameSession, actions: &mut Vec<Action>) {
    let Some(report) = session.construction_report() else {
        return;
    };
    kit::section(ui, &tr!("economy.budget_tab.construction"), |ui| {
        kit::stat_row(
            ui,
            &tr!("economy.construction.all_labour"),
            moc_core::i18n::number(f64::from(report.labour), 0),
        );
        ui.label(
            egui::RichText::new(tr!("economy.construction.companies_may_use"))
                .color(theme::text_dim()),
        )
        .on_hover_text(tr!("economy.construction.companies_may_use_hover"));
        if let Some(allotment) = allotment_controls(ui, report.national, report.labour) {
            actions.push(Action::SetCompanyBuilding(allotment));
        }
        widgets::caption(ui, &tr!("economy.construction.states_may_differ"));
    });
}

fn budget_tab(ui: &mut egui::Ui, session: &GameSession, actions: &mut Vec<Action>) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("economy budget")
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let Some(report) = session.treasury_report() else {
                ui.add_space(8.0);
                kit::empty_note(ui, &tr!("economy.budget_tab.observer_game_has_no_treasury"));
                return;
            };
            let net = report.net();
            let good_or_bad = match net.0.cmp(&0) {
                std::cmp::Ordering::Greater => theme::good(),
                std::cmp::Ordering::Less => theme::danger(),
                std::cmp::Ordering::Equal => theme::text_dim(),
            };
            ui.horizontal(|ui| {
                kit::kpi(
                    ui,
                    &tr!("economy.budget_tab.treasury"),
                    report.balance.to_string(),
                    if report.balance.is_negative() {
                        theme::danger()
                    } else {
                        theme::accent_hi()
                    },
                );
                ui.add_space(24.0);
                kit::kpi(
                    ui,
                    &if net.0 >= 0 {
                        tr!("economy.budget_tab.surplus_week")
                    } else {
                        tr!("economy.budget_tab.deficit_week")
                    },
                    format!("{}{}", if net.0 > 0 { "+" } else { "" }, net.digits()),
                    good_or_bad,
                );
            });

            if let Some(policy) = session.tax_policy() {
                taxes_section(ui, policy, actions);
            }
            construction_section(ui, session, actions);

            kit::section(ui, &tr!("economy.budget_tab.coming"), |ui| {
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.tax_wages"),
                    report.wages.digits(),
                    theme::text(),
                );
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.tax_profit"),
                    report.profits.digits(),
                    theme::text(),
                );
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.tax_companies"),
                    report.company.digits(),
                    theme::text(),
                );
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.tax_shares"),
                    report.share_trade.digits(),
                    theme::text(),
                );
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.dividends"),
                    report.dividends.digits(),
                    theme::text(),
                );
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.everything"),
                    report.income.digits(),
                    theme::good(),
                );
            });

            if !report.by_building.is_empty() {
                kit::section(ui, &tr!("economy.budget_tab.paid_by"), |ui| {
                    for (building, amount) in &report.by_building {
                        kit::stat_row(ui, building, amount.digits());
                    }
                });
            }
            if !report.by_province.is_empty() {
                kit::section(
                    ui,
                    &tr!(
                        "economy.budget_tab.raised_provinces_paying_province_s",
                        provinces_paying = report.provinces_paying,
                        value1 = if report.provinces_paying == 1 {
                            ""
                        } else {
                            "s"
                        }
                    ),
                    |ui| {
                        for (province, amount) in &report.by_province {
                            kit::stat_row(ui, province, amount.digits());
                        }
                        if report.provinces_paying > report.by_province.len() {
                            kit::empty_note(
                                ui,
                                &tr!(
                                    "economy.budget_tab.by_province_more",
                                    by_province =
                                        report.provinces_paying - report.by_province.len()
                                ),
                            );
                        }
                    },
                );
            }

            kit::section(ui, &tr!("economy.budget_tab.going_out"), |ui| {
                kit::stat_row_in(
                    ui,
                    &tr!("economy.budget_tab.everything_2"),
                    report.expenses.digits(),
                    if report.expenses.0 > 0 {
                        theme::danger()
                    } else {
                        theme::text_dim()
                    },
                );
                if report.expenses.0 == 0 {
                    kit::empty_note(ui, &tr!("economy.budget_tab.nothing_spent_yet_no_upkeep"));
                }
            });
            ui.add_space(4.0);
            widgets::caption(ui, &tr!("economy.budget_tab.last_week_s_figures"));
        });
}

/// The two taxes a government sets: its share of its own buildings' profit, and the company tax.
fn taxes_section(ui: &mut egui::Ui, policy: moc_core::tax::Policy, actions: &mut Vec<Action>) {
    kit::section(ui, &tr!("economy.budget_tab.taxes_you_set"), |ui| {
        let mut changed = policy;
        let mut moved = false;
        for (label, hover, rate) in [
            (
                tr!("economy.budget_tab.state_profit_share"),
                tr!("economy.budget_tab.state_profit_share_hover"),
                &mut changed.state_profit,
            ),
            (
                tr!("economy.budget_tab.company_tax"),
                tr!("economy.budget_tab.company_tax_hover"),
                &mut changed.company,
            ),
        ] {
            let mut percent = (*rate * 100.0).round();
            ui.label(egui::RichText::new(label).color(theme::text_dim()))
                .on_hover_text(&hover);
            let slider = ui
                .add(
                    egui::Slider::new(&mut percent, 0.0..=100.0)
                        .suffix("%")
                        .step_by(1.0),
                )
                .on_hover_text(&hover);
            if slider.changed() {
                *rate = percent / 100.0;
                moved = true;
            }
        }
        // Trades are taxed lightly: a tenth is the most.
        let mut percent = changed.share_trade * 100.0;
        let hover = tr!("economy.budget_tab.share_trade_hover");
        ui.label(
            egui::RichText::new(tr!("economy.budget_tab.share_trade")).color(theme::text_dim()),
        )
        .on_hover_text(&hover);
        let slider = ui
            .add(
                egui::Slider::new(
                    &mut percent,
                    0.0..=crate::session::MOST_SHARE_TRADE_TAX * 100.0,
                )
                .suffix("%")
                .fixed_decimals(1)
                .step_by(0.1),
            )
            .on_hover_text(&hover);
        if slider.changed() {
            changed.share_trade = percent / 100.0;
            moved = true;
        }
        if moved {
            actions.push(Action::SetTaxPolicy(changed));
        }
    });
}

// ---------------------------------------------------------------- companies

/// Money a company holds or makes, rounded for reading.
fn money(amount: f64) -> String {
    moc_core::Money(amount.round() as i64).digits()
}

fn companies_tab(ui: &mut egui::Ui, session: &GameSession, state: &mut EconomyState) {
    let list = session.company_list();
    let rows = &list.rows;
    if rows.is_empty() {
        ui.add_space(8.0);
        kit::empty_note(ui, &tr!("economy.companies.none"));
        return;
    }
    let buildings: u32 = rows.iter().map(|row| row.buildings).sum();
    let tax: f64 = rows.iter().map(|row| row.tax).sum();
    kit::stat_row(
        ui,
        &tr!("economy.companies.count"),
        moc_core::i18n::integer(rows.len() as i64),
    );
    kit::stat_row(
        ui,
        &tr!("economy.companies.buildings_owned"),
        moc_core::i18n::integer(i64::from(buildings)),
    );
    kit::stat_row(ui, &tr!("economy.companies.tax_paid"), money(tax));
    ui.add_space(4.0);
    let news = session.company_news();
    if !news.is_empty() {
        egui::CollapsingHeader::new(
            egui::RichText::new(tr!("economy.companies.lately")).font(theme::strong(13.0)),
        )
        .id_salt("company news")
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("company news list")
                .max_height(160.0)
                .show(ui, |ui| {
                    for line in &news {
                        ui.label(
                            egui::RichText::new(line)
                                .size(12.0)
                                .color(theme::text_dim()),
                        );
                    }
                });
        });
        ui.add_space(4.0);
    }
    ui.add(
        egui::TextEdit::singleline(&mut state.company_search)
            .hint_text(tr!("economy.companies.search"))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);
    let sought = state.company_search.to_lowercase();
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .id_salt("economy companies")
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for row in rows.iter().filter(|row| {
                row.name.to_lowercase().contains(&sought)
                    || row.lines.to_lowercase().contains(&sought)
            }) {
                company_card(ui, row);
                ui.add_space(3.0);
            }
        });
}

fn company_card(ui: &mut egui::Ui, row: &crate::session::CompanyRow) {
    kit::framed(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&row.name).font(theme::strong(14.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // A sign as well as a colour: up, down or neither.
                let (colour, sign) = if row.profit >= 0.5 {
                    (theme::good(), "+")
                } else if row.profit <= -0.5 {
                    (theme::danger(), "")
                } else {
                    (theme::text_dim(), "")
                };
                ui.label(
                    egui::RichText::new(tr!(
                        "economy.companies.week",
                        amount = format!("{sign}{}", money(row.profit))
                    ))
                    .color(colour),
                );
            });
        });
        ui.label(
            egui::RichText::new(match &row.listed {
                Some((exchange, price)) => tr!(
                    "economy.companies.listed_on",
                    exchange = exchange.clone(),
                    price = moc_core::i18n::number(*price, 2)
                ),
                None => tr!("economy.companies.private"),
            })
            .size(12.0)
            .color(theme::text_dim()),
        );
        ui.label(
            egui::RichText::new(tr!(
                "economy.companies.lines_and_size",
                lines = row.lines.clone(),
                count = moc_core::i18n::integer(i64::from(row.buildings))
            ))
            .size(12.0)
            .color(theme::text_dim()),
        );
        egui::CollapsingHeader::new(
            egui::RichText::new(tr!("economy.companies.details")).size(12.0),
        )
        .id_salt(("company", row.id))
        .show(ui, |ui| {
            kit::stat_row(ui, &tr!("economy.companies.cash"), money(row.cash));
            kit::stat_row(ui, &tr!("economy.companies.tax_week"), money(row.tax));
            for (kind, count) in &row.held {
                kit::stat_row(ui, kind, moc_core::i18n::integer(i64::from(*count)));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_companies_and_budget_tabs_draw_and_ask_for_nothing_unasked() {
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
        state.industry.place(plot, moc_core::Building::Field, 9);
        state
            .industry
            .assign(plot, moc_core::Building::Field, wheat, 9);
        state.seed_companies(&catalogue);
        let companies = session.company_list();
        assert!(!companies.rows.is_empty());
        assert_eq!(
            companies.rows.iter().map(|row| row.buildings).sum::<u32>(),
            9
        );
        for tab in [2, 3, 4] {
            let mut bar = CommandBar::default();
            bar.economy.tab = tab;
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let mut actions = Vec::new();
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    panel(ui, &session, &mut bar, &mut actions);
                });
            }
            assert!(actions.is_empty());
        }
    }
}
