//! The country panel: what opens down the left when the player clicks a country, their own from the rail or another
//! from the map.
//!
//! It is the province sidebar's cousin, with tabs of its own: **Info** and **Diplomacy**. Diplomacy holds the first thing one country can ask of another, **transit access** (`docs/trade-and-ports.md`):
//! the form to ask for a share of its ports and name a price a week, and, once there are talks, the terms on the
//! table and the answers open to the player.
//!
//! The same cards are listed in the Diplomacy panel on the left edge, which holds every agreement and offer the
//! player is party to, so an offer another country makes can be found and answered wherever the player is looking.

use moc_core::tr;
use std::collections::BTreeMap;

use moc_core::diplomacy::{
    CAPACITY_VALUE, EMBARGO_HIT, EMBARGO_HIT_BOTH, LEAST_SHARE, MOST_LENT, Release, Transit,
    describe_opinion, fair_payment,
};
use moc_core::{Campaign, CountryTag, ReleaseReply, TransitReply};

use super::icons::Icon;
use super::{Action, kit, theme, widgets};
use crate::session::GameSession;

/// The tabs of the country panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CountryTab {
    #[default]
    Info,
    Diplomacy,
}

/// What the panel remembers between frames: its tab, and the terms being typed.
#[derive(Debug, Clone, Default)]
pub struct CountryPanel {
    pub tab: CountryTab,
    /// The request being drafted: a share as a percentage, and the price a week; `None` until the player touches them,
    /// so that the price follows the share until then.
    request: Option<(f32, i64)>,
    /// The country the draft is for: choosing another starts again.
    draft_for: Option<CountryTag>,
    /// Counter-offers being drafted, by agreement.
    counters: BTreeMap<u32, (f32, i64)>,
    /// Whether the request being drafted is to be under the host's trade restrictions.
    restricted: bool,
    /// The embargo being drafted: whether it stops what the other sells to us, and what we sell to them.
    embargo_from: bool,
    embargo_to: bool,
    /// The offer being drafted to have an embargo lifted: what to pay, and the promise in months.
    release: Option<(i64, u32)>,
    /// Counter-offers to talks about an embargo, by id.
    release_counters: BTreeMap<u32, (i64, u32)>,
    /// Whether a counter-offer to a transit agreement is to be under the host's trade restrictions, by id.
    restricted_counters: BTreeMap<u32, bool>,
}

impl CountryPanel {
    /// Whether a counter-offer to this agreement is, as drafted, to be under trade restrictions: as the terms stand
    /// until the player says otherwise.
    fn restricted_counter(&self, transit: &Transit) -> bool {
        self.restricted_counters
            .get(&transit.id)
            .copied()
            .unwrap_or(transit.restricted)
    }
}

/// Days in a month, for a promise named in months.
const MONTH: u32 = 30;

/// The panel itself, drawn into the left side. Returns whether it was closed.
///
/// Another country's has an Info tab and a Diplomacy tab; the player's own has only what is known of it, since
/// there is nobody to treat with.
pub fn panel(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    country: CountryTag,
    width: f32,
    actions: &mut Vec<Action>,
) -> bool {
    let mut closed = false;
    egui::Panel::left("country panel")
        .exact_size(width)
        .frame(kit::panel_frame())
        .show(ui, |ui| {
            let Some(found) = session.state.country(country) else {
                return;
            };
            let own = session.state.player == Some(country);
            closed = kit::panel_header(
                ui,
                Some(Icon::Country),
                &found.name,
                Some(&if own {
                    tr!("country.panel.your_country")
                } else {
                    tr!("country.panel.country")
                }),
            );
            if !own {
                let mut index = usize::from(panel.tab == CountryTab::Diplomacy);
                if kit::tabs(
                    ui,
                    &mut index,
                    &[&tr!("country.panel.info"), &tr!("country.panel.diplomacy")],
                ) {
                    panel.tab = if index == 1 {
                        CountryTab::Diplomacy
                    } else {
                        CountryTab::Info
                    };
                }
            }
            ui.add_space(2.0);
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("country", own, panel.tab == CountryTab::Diplomacy))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match panel.tab {
                        _ if own => info_tab(ui, session, country),
                        CountryTab::Info => info_tab(ui, session, country),
                        CountryTab::Diplomacy => {
                            diplomacy_tab(ui, panel, session, country, actions)
                        }
                    }
                });
        });
    closed
}

/// What is known of the country.
fn info_tab(ui: &mut egui::Ui, session: &GameSession, tag: CountryTag) {
    let Some(country) = session.state.country(tag) else {
        return;
    };
    ui.add_space(6.0);
    widgets::stat(ui, &tr!("country.info_tab.tag"), tag.to_string());
    widgets::stat(
        ui,
        &tr!("country.info_tab.people"),
        super::format_population(country.population),
    );
    let provinces = session
        .state
        .province_owners
        .iter()
        .filter(|owner| **owner == Some(tag))
        .count();
    widgets::stat(
        ui,
        &tr!("country.info_tab.provinces"),
        provinces.to_string(),
    );
    if let Some(capital) = country.capital
        && let Some(name) = session.province_name(moc_map::ProvinceId(capital))
    {
        widgets::stat(ui, &tr!("country.info_tab.capital"), name);
    }
    let capacity = country.market.trade_capacity_total();
    widgets::stat(
        ui,
        &tr!("country.info_tab.trade_capacity"),
        if capacity > 0.0 {
            tr!(
                "country.info_tab.capacity_week",
                capacity = moc_core::i18n::number((capacity) as f64, 0)
            )
        } else {
            tr!("country.info_tab.none_no_ports")
        },
    );
    let (lent, borrowed) = session.state.diplomacy.lent(tag);
    if lent > 0.0 {
        widgets::stat(
            ui,
            &tr!("country.info_tab.lent_others"),
            tr!(
                "country.info_tab.lent_its_ports",
                lent = moc_core::i18n::number((lent * 100.0) as f64, 0)
            ),
        );
    }
    if borrowed > 0.0 {
        widgets::stat(
            ui,
            &tr!("country.info_tab.borrowed_from_others"),
            tr!(
                "country.info_tab.borrowed_their_ports",
                borrowed = moc_core::i18n::number((borrowed * 100.0) as f64, 0)
            ),
        );
    }
    // Who it is in trade: how it will answer.
    if session.state.ai_enabled && session.state.player != Some(tag) {
        let personality = crate::ai_trade::Personality::of(tag);
        ui.add_space(8.0);
        widgets::caption(ui, &tr!("country.info_tab.trade_it"));
        ui.label(
            egui::RichText::new(tr!(
                "country.info_tab.personality_it_describe",
                personality = personality.name(),
                describe = personality.describe()
            ))
            .size(13.0)
            .color(theme::text()),
        );
    }
}

/// The request form, and whatever is open between the two countries.
fn diplomacy_tab(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    other: CountryTag,
    actions: &mut Vec<Action>,
) {
    let Some(player) = session.state.player else {
        return;
    };
    ui.add_space(6.0);
    relations_section(ui, panel, session, player, other, actions);
    ui.add_space(10.0);
    embargo_section(ui, panel, session, player, other, actions);
    ui.add_space(10.0);
    widgets::caption(ui, &tr!("country.diplomacy_tab.transit_access"));
    ui.label(
        egui::RichText::new(tr!("country.diplomacy_tab.country_with_no_ports_can"))
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
    );
    ui.add_space(6.0);
    if let Some(open) = session.state.diplomacy.between(player, other) {
        agreement_card(ui, panel, session, open, player, actions);
    } else {
        request_form(ui, panel, session, player, other, actions);
    }
    // What has been said between them lately.
    let notices: Vec<_> = session
        .state
        .diplomacy
        .notices_for(player)
        .filter(|notice| notice.text.contains(other.as_str()))
        .collect();
    if !notices.is_empty() {
        ui.add_space(10.0);
        widgets::caption(ui, &tr!("country.notices.recently"));
        for notice in notices.iter().rev().take(5) {
            ui.label(
                egui::RichText::new(&notice.text)
                    .size(12.0)
                    .color(theme::text_dim()),
            );
        }
    }
}

/// The form for a new request: how much of their ports, and what to pay.
fn request_form(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    player: CountryTag,
    other: CountryTag,
    actions: &mut Vec<Action>,
) {
    if panel.draft_for != Some(other) {
        panel.draft_for = Some(other);
        panel.request = None;
    }
    let total = session
        .state
        .country(other)
        .map_or(0.0, |country| country.market.trade_capacity_total());
    let (lent, _) = session.state.diplomacy.lent(other);
    let free = (MOST_LENT - lent).max(0.0);
    if total < 1.0 {
        ui.label(
            egui::RichText::new(tr!(
                "country.request_form.name_has_no_ports_so",
                name = session
                    .state
                    .country(other)
                    .map_or_else(|| tr!("country.notices.they"), |c| c.name.clone())
            ))
            .size(13.0)
            .color(theme::danger()),
        );
        return;
    }
    let (mut share, mut payment) = panel.request.unwrap_or_else(|| {
        let share = 20.0f32.min(free * 100.0);
        (share, fair_payment(total, share / 100.0))
    });
    let mut edited_share = false;
    let mut edited_payment = false;
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(tr!("country.request_form.share_their_trade_capacity"));
                edited_share = ui
                    .add(
                        egui::DragValue::new(&mut share)
                            .range(LEAST_SHARE * 100.0..=free.max(LEAST_SHARE) * 100.0)
                            .speed(0.5)
                            .suffix("%"),
                    )
                    .changed();
            });
            ui.label(
                egui::RichText::new(tr!(
                    "country.request_form.share_total_week_their_ports",
                    share = moc_core::i18n::number((total * share / 100.0) as f64, 0),
                    total = moc_core::i18n::number((total) as f64, 0)
                ))
                .size(12.0)
                .color(theme::text_dim()),
            );
            if edited_share && panel.request.is_none() {
                payment = fair_payment(total, share / 100.0);
            }
            ui.horizontal(|ui| {
                ui.label(tr!("country.request_form.you_pay_them"));
                edited_payment = ui
                    .add(
                        egui::DragValue::new(&mut payment)
                            .range(0..=i64::MAX / 4)
                            .speed(5.0)
                            .suffix(tr!("country.request_form.gsc_week")),
                    )
                    .changed();
            });
            let fair = fair_payment(total, share / 100.0);
            ui.label(
                egui::RichText::new(tr!(
                    "country.request_form.fair_price_would_be_about",
                    fair = fair,
                    CAPACITY_VALUE = moc_core::i18n::number((CAPACITY_VALUE) as f64, 0)
                ))
                .size(12.0)
                .color(theme::text_dim())
                .italics(),
            );
            ui.checkbox(
                &mut panel.restricted,
                tr!("country.request_form.under_their_trade_restrictions"),
            )
            .on_hover_text(tr!("country.request_form.your_trade_through_their_ports"));
            if ui
                .button(tr!("country.request_form.send_request"))
                .clicked()
            {
                actions.push(Action::TransitRequest(
                    other,
                    share / 100.0,
                    payment,
                    panel.restricted,
                ));
            }
        });
    if edited_share || edited_payment {
        panel.request = Some((share, payment));
        // A share changed after the price was set by hand keeps the price the player chose.
    }
    let _ = player;
}

/// One agreement or offer, with the answers open to the player.
pub fn agreement_card(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    transit: &Transit,
    player: CountryTag,
    actions: &mut Vec<Action>,
) {
    let other = transit.other(player);
    let name = session
        .state
        .country(other)
        .map_or(other.to_string(), |country| country.name.clone());
    let total = session
        .state
        .country(transit.grantor)
        .map_or(0.0, |country| country.market.trade_capacity_total());
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let headline = if transit.requester == player {
                tr!("country.agreement_card.you_use_name_s_ports", name = name)
            } else {
                tr!("country.agreement_card.name_uses_your_ports", name = name)
            };
            ui.label(
                egui::RichText::new(headline)
                    .size(13.0)
                    .color(theme::text())
                    .strong(),
            );
            ui.label(
                egui::RichText::new(tr!(
                    "country.agreement_card.share_ports_total_week_payment",
                    share = moc_core::i18n::number((transit.share * 100.0) as f64, 0),
                    total = moc_core::i18n::number((transit.share * total) as f64, 0),
                    payment = transit.payment
                ))
                .size(13.0)
                .color(theme::text()),
            );
            ui.label(
                egui::RichText::new(if transit.restricted {
                    tr!("country.agreement_card.under_host_s_trade_restrictions")
                } else {
                    tr!("country.agreement_card.no_trade_restrictions_its_embargoes")
                })
                .size(12.0)
                .color(theme::text_dim()),
            );
            if transit.is_active() {
                ui.label(
                    egui::RichText::new(tr!("country.agreement_card.force"))
                        .size(12.0)
                        .color(theme::accent()),
                );
                if ui
                    .button(tr!("country.agreement_card.end_agreement"))
                    .clicked()
                {
                    actions.push(Action::TransitEnd(transit.id));
                }
            } else if transit.awaits(player) {
                ui.label(
                    egui::RichText::new(tr!(
                        "country.agreement_card.name_these_terms_your_answer",
                        name = name,
                        value1 = if transit.offered_by == other {
                            tr!("country.agreement_card.offers")
                        } else {
                            tr!("country.agreement_card.waits_on")
                        }
                    ))
                    .size(12.0)
                    .color(theme::warn()),
                );
                ui.horizontal(|ui| {
                    if ui.button(tr!("country.agreement_card.accept")).clicked() {
                        actions.push(Action::TransitAnswer(transit.id, TransitReply::Accept));
                    }
                    if ui.button(tr!("country.agreement_card.reject")).clicked() {
                        actions.push(Action::TransitAnswer(transit.id, TransitReply::Reject));
                    }
                });
                let (mut share, mut payment) = panel
                    .counters
                    .get(&transit.id)
                    .copied()
                    .unwrap_or((transit.share * 100.0, transit.payment));
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(tr!("country.agreement_card.or_offer"));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut share)
                                .range(LEAST_SHARE * 100.0..=MOST_LENT * 100.0)
                                .speed(0.5)
                                .suffix("%"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut payment)
                                .range(0..=i64::MAX / 4)
                                .speed(5.0)
                                .suffix(tr!("country.agreement_card.week")),
                        )
                        .changed();
                    if ui.button(tr!("country.agreement_card.counter")).clicked() {
                        actions.push(Action::TransitAnswer(
                            transit.id,
                            TransitReply::Counter {
                                share: share / 100.0,
                                payment,
                                restricted: panel.restricted_counter(transit),
                            },
                        ));
                    }
                });
                let mut restricted = panel.restricted_counter(transit);
                if ui
                    .checkbox(
                        &mut restricted,
                        tr!("country.agreement_card.under_host_s_trade_restrictions_2"),
                    )
                    .changed()
                {
                    panel.restricted_counters.insert(transit.id, restricted);
                }
                if changed {
                    panel.counters.insert(transit.id, (share, payment));
                }
            } else {
                ui.label(
                    egui::RichText::new(tr!(
                        "country.agreement_card.waiting_name_answer",
                        name = name
                    ))
                    .size(12.0)
                    .color(theme::text_dim())
                    .italics(),
                );
                if ui.button(tr!("country.agreement_card.withdraw")).clicked() {
                    actions.push(Action::TransitEnd(transit.id));
                }
            }
        });
    ui.add_space(4.0);
}

/// Everything the player is party to, on the left edge: the offers waiting for an answer first.
pub fn inbox(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    actions: &mut Vec<Action>,
) {
    let Some(player) = session.state.player else {
        ui.label(
            egui::RichText::new(tr!("country.inbox.take_charge_country_treat_with"))
                .size(12.0)
                .color(theme::text_dim())
                .italics(),
        );
        return;
    };
    let mut all: Vec<&Transit> = session.state.diplomacy.of(player).collect();
    all.sort_by_key(|transit| (!transit.awaits(player), transit.id));
    let releases: Vec<&Release> = session.state.diplomacy.releases_of(player).collect();
    let embargoes: Vec<&moc_core::Embargo> = session
        .state
        .diplomacy
        .embargoes()
        .iter()
        .filter(|embargo| embargo.by == player || embargo.against == player)
        .collect();
    if !embargoes.is_empty() {
        widgets::caption(ui, &tr!("country.embargoes.heading"));
        for embargo in &embargoes {
            let (other, mine) = if embargo.by == player {
                (embargo.against, true)
            } else {
                (embargo.by, false)
            };
            let name = session
                .state
                .country(other)
                .map_or(other.to_string(), |country| country.name.clone());
            let how = match (embargo.to_them, embargo.from_them) {
                (true, true) => tr!("country.inbox.both_ways"),
                (true, false) => {
                    if mine {
                        tr!("country.inbox.you_sell_them_nothing")
                    } else {
                        tr!("country.inbox.they_sell_you_nothing")
                    }
                }
                _ => {
                    if mine {
                        tr!("country.inbox.you_buy_nothing_from_them")
                    } else {
                        tr!("country.inbox.they_buy_nothing_from_you")
                    }
                }
            };
            ui.label(
                egui::RichText::new(tr!(
                    "country.inbox.you_name_how",
                    value1 = if mine {
                        tr!("country.inbox.yours_on")
                    } else {
                        tr!("country.inbox.theirs_on_you")
                    },
                    name = name,
                    value2 = how
                ))
                .size(13.0)
                .color(if mine { theme::warn() } else { theme::danger() }),
            );
            if let Some(why) = embargo_reason(session, embargo) {
                ui.label(egui::RichText::new(why).size(12.0).color(theme::text_dim()));
            }
        }
        ui.add_space(6.0);
    }
    for release in &releases {
        release_card(ui, panel, release, player, session, actions);
    }
    if all.is_empty() && releases.is_empty() && embargoes.is_empty() {
        ui.label(
            egui::RichText::new(tr!("country.inbox.no_agreements_no_offers_click"))
                .size(12.0)
                .color(theme::text_dim())
                .italics(),
        );
    }
    for transit in all {
        agreement_card(ui, panel, session, transit, player, actions);
    }
    let notices: Vec<_> = session.state.diplomacy.notices_for(player).collect();
    if !notices.is_empty() {
        ui.add_space(8.0);
        widgets::caption(ui, &tr!("country.notices.recently"));
        for notice in notices.iter().rev().take(8) {
            ui.label(
                egui::RichText::new(&notice.text)
                    .size(12.0)
                    .color(theme::text_dim()),
            );
        }
    }
}

/// How they stand with the player, and the means to work on it.
fn relations_section(
    ui: &mut egui::Ui,
    _panel: &mut CountryPanel,
    session: &GameSession,
    player: CountryTag,
    other: CountryTag,
    actions: &mut Vec<Action>,
) {
    widgets::caption(ui, &tr!("country.relations.heading"));
    let value = session.state.diplomacy.opinion(other, player);
    ui.label(
        egui::RichText::new(tr!(
            "country.relations.their_opinion",
            opinion = describe_opinion(value),
            value = moc_core::i18n::signed(f64::from(value), 0)
        ))
        .size(13.0)
        .color(theme::text()),
    );
    // -100 to 100 as a bar, hostile red to devoted green.
    let fraction = (value + 100.0) / 200.0;
    widgets::meter(
        ui,
        fraction,
        if value <= -20.0 {
            theme::danger()
        } else if value < 20.0 {
            theme::warn()
        } else {
            theme::accent()
        },
    );
    ui.label(
        egui::RichText::new(tr!(
            "country.relations_section.it_moves_slowly_campaign_improve"
        ))
        .size(12.0)
        .color(theme::text_dim())
        .italics(),
    );
    let running = session.state.diplomacy.campaign_of(player, other);
    ui.horizontal(|ui| {
        for (kind, label) in [
            (
                Campaign::Improve,
                tr!("country.relations_section.improve_relations"),
            ),
            (
                Campaign::Worsen,
                tr!("country.relations_section.worsen_relations"),
            ),
        ] {
            let on = running == Some(kind);
            let button = egui::Button::new(egui::RichText::new(label).color(if on {
                theme::background()
            } else {
                theme::text()
            }))
            .fill(if on {
                theme::accent()
            } else {
                theme::panel_raised()
            });
            if ui.add(button).clicked() {
                actions.push(Action::Campaign(other, if on { None } else { Some(kind) }));
            }
        }
        if running.is_some() && ui.button(tr!("country.relations_section.stop")).clicked() {
            actions.push(Action::Campaign(other, None));
        }
    });
}

/// Why a country nobody plays laid an embargo, in words, if it said.
fn embargo_reason(session: &GameSession, embargo: &moc_core::Embargo) -> Option<String> {
    match embargo.reason {
        moc_core::EmbargoReason::Unstated => None,
        moc_core::EmbargoReason::Spite => Some(tr!("country.embargo_reason.why_it_thinks_too_ill")),
        moc_core::EmbargoReason::Leverage => {
            Some(tr!("country.embargo_reason.why_press_country_that_leans"))
        }
        moc_core::EmbargoReason::Protect(good) => Some(tr!(
            "country.embargo_reason.why_protect_its_lowercase_industry",
            value1 = session.catalogue().get(good).map_or_else(
                || tr!("country.embargo_reason.own"),
                |good| good.name.to_lowercase()
            )
        )),
    }
}

/// What each has embargoed of the other, and the means to lay one, lift one or negotiate one away.
fn embargo_section(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    player: CountryTag,
    other: CountryTag,
    actions: &mut Vec<Action>,
) {
    widgets::caption(ui, &tr!("country.embargo_form.heading"));
    let words = |embargo: &moc_core::Embargo, by_player: bool| -> String {
        match (embargo.to_them, embargo.from_them, by_player) {
            (true, true, true) => tr!("country.embargo_section.you_they_trade_nothing_with"),
            (true, true, false) => tr!("country.embargo_section.they_you_trade_nothing_with"),
            (true, false, true) => tr!("country.embargo_section.you_sell_them_nothing"),
            (false, true, true) => tr!("country.embargo_section.you_buy_nothing_from_them"),
            (true, false, false) => tr!("country.embargo_section.they_sell_you_nothing"),
            (false, true, false) => tr!("country.embargo_section.they_buy_nothing_from_you"),
            (false, false, _) => String::new(),
        }
    };
    let mine = session.state.diplomacy.embargo(player, other).copied();
    let theirs = session.state.diplomacy.embargo(other, player).copied();
    if let Some(embargo) = mine {
        ui.label(
            egui::RichText::new(tr!(
                "country.embargo_section.your_embargo_true",
                value1 = words(&embargo, true)
            ))
            .size(13.0)
            .color(theme::warn()),
        );
        if ui
            .button(tr!("country.embargo_section.lift_your_embargo"))
            .clicked()
        {
            actions.push(Action::LiftEmbargo(other));
        }
        if theirs.is_some() {
            ui.label(
                egui::RichText::new(tr!("country.embargo_section.theirs_stands_whatever_you_do"))
                    .size(12.0)
                    .color(theme::text_dim())
                    .italics(),
            );
        }
    } else {
        egui::Frame::new()
            .fill(theme::panel_raised())
            .stroke(egui::Stroke::new(1.0, theme::border()))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.checkbox(
                    &mut panel.embargo_from,
                    tr!("country.embargo_section.they_cannot_trade_us"),
                );
                ui.checkbox(
                    &mut panel.embargo_to,
                    tr!("country.embargo_section.we_cannot_trade_them"),
                );
                let hit = match (panel.embargo_from, panel.embargo_to) {
                    (true, true) => Some(EMBARGO_HIT_BOTH),
                    (false, false) => None,
                    _ => Some(EMBARGO_HIT),
                };
                ui.label(
                    egui::RichText::new(match hit {
                        Some(hit) => tr!(
                            "country.embargo_section.their_opinion_you_falls_by",
                            hit = moc_core::i18n::number((hit) as f64, 0)
                        ),
                        None => tr!("country.embargo_section.choose_what_embargo_stops"),
                    })
                    .size(12.0)
                    .color(theme::text_dim())
                    .italics(),
                );
                ui.add_enabled_ui(hit.is_some(), |ui| {
                    if ui
                        .button(tr!("country.embargo_section.impose_embargo"))
                        .clicked()
                    {
                        actions.push(Action::Embargo(other, panel.embargo_to, panel.embargo_from));
                    }
                });
            });
    }
    if let Some(embargo) = theirs {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr!(
                "country.embargo_section.their_embargo_false",
                value1 = words(&embargo, false)
            ))
            .size(13.0)
            .color(theme::danger()),
        );
        if let Some(why) = embargo_reason(session, &embargo) {
            ui.label(egui::RichText::new(why).size(12.0).color(theme::text_dim()));
        }
        if let Some(release) = session.state.diplomacy.release_between(player, other) {
            release_card(ui, panel, release, player, session, actions);
        } else {
            release_form(ui, panel, player, other, actions);
        }
    }
}

/// The form to offer money and a promise to have their embargo lifted.
fn release_form(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    _player: CountryTag,
    other: CountryTag,
    actions: &mut Vec<Action>,
) {
    let (mut payment, mut months) = panel.release.unwrap_or((1_000, 24));
    let mut changed = false;
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(tr!("country.release_form.offer_them_money_once_your"))
                    .size(12.0)
                    .color(theme::text_dim())
                    .italics(),
            );
            ui.horizontal(|ui| {
                ui.label(tr!("country.release_form.you_pay"));
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut payment)
                            .range(0..=i64::MAX / 4)
                            .speed(25.0)
                            .suffix(tr!("country.release_form.gsc")),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label(tr!("country.release_form.promise_not_embargo_them"));
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut months)
                            .range(0..=240)
                            .suffix(tr!("country.release_form.months")),
                    )
                    .changed();
            });
            if ui
                .button(tr!("country.release_form.negotiate_embargo"))
                .clicked()
            {
                actions.push(Action::ProposeRelease(other, payment, months * MONTH));
            }
        });
    if changed {
        panel.release = Some((payment, months));
    }
}

/// Talks about an embargo, and the answers open to the player.
pub fn release_card(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    release: &Release,
    player: CountryTag,
    session: &GameSession,
    actions: &mut Vec<Action>,
) {
    let other = release.other(player);
    let name = session
        .state
        .country(other)
        .map_or(other.to_string(), |country| country.name.clone());
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let headline = if release.payer == player {
                tr!("country.release_card.you_ask_name_lift_its", name = name)
            } else {
                tr!("country.release_card.name_asks_you_lift_your", name = name)
            };
            ui.label(
                egui::RichText::new(headline)
                    .size(13.0)
                    .color(theme::text())
                    .strong(),
            );
            ui.label(
                egui::RichText::new(tr!(
                    "country.release_card.payment_gsc_once_promise_month",
                    payment = release.payment,
                    month = release.guarantee_days / MONTH
                ))
                .size(13.0)
                .color(theme::text()),
            );
            if release.awaits(player) {
                ui.horizontal(|ui| {
                    if ui.button(tr!("country.release_card.accept")).clicked() {
                        actions.push(Action::ReleaseAnswer(release.id, ReleaseReply::Accept));
                    }
                    if ui.button(tr!("country.release_card.reject")).clicked() {
                        actions.push(Action::ReleaseAnswer(release.id, ReleaseReply::Reject));
                    }
                });
                let (mut payment, mut months) = panel
                    .release_counters
                    .get(&release.id)
                    .copied()
                    .unwrap_or((release.payment, release.guarantee_days / MONTH));
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(tr!("country.release_card.or_offer"));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut payment)
                                .range(0..=i64::MAX / 4)
                                .speed(25.0)
                                .suffix(tr!("country.release_card.gsc")),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut months)
                                .range(0..=240)
                                .suffix(tr!("country.release_card.months")),
                        )
                        .changed();
                    if ui.button(tr!("country.release_card.counter")).clicked() {
                        actions.push(Action::ReleaseAnswer(
                            release.id,
                            ReleaseReply::Counter {
                                payment,
                                guarantee_days: months * MONTH,
                            },
                        ));
                    }
                });
                if changed {
                    panel.release_counters.insert(release.id, (payment, months));
                }
            } else {
                ui.label(
                    egui::RichText::new(tr!(
                        "country.release_card.waiting_name_answer",
                        name = name
                    ))
                    .size(12.0)
                    .color(theme::text_dim())
                    .italics(),
                );
                if ui.button(tr!("country.release_card.withdraw")).clicked() {
                    actions.push(Action::ReleaseEnd(release.id));
                }
            }
        });
    ui.add_space(4.0);
}
