//! The country panel: what opens down the left when the player clicks another country.
//!
//! It is the province sidebar's cousin, with tabs of its own: **Info**, **Diplomacy**, and a third that is empty for
//! now. Diplomacy holds the first thing one country can ask of another, **transit access** (`docs/trade-and-ports.md`):
//! the form to ask for a share of its ports and name a price a week, and, once there are talks, the terms on the
//! table and the answers open to the player.
//!
//! The same cards are listed in the Diplomacy panel on the left edge, which holds every agreement and offer the
//! player is party to, so an offer another country makes can be found and answered wherever the player is looking.

use std::collections::BTreeMap;

use moc_core::diplomacy::{
    CAPACITY_VALUE, EMBARGO_HIT, EMBARGO_HIT_BOTH, LEAST_SHARE, MOST_LENT, Release, Transit,
    describe_opinion, fair_payment,
};
use moc_core::{Campaign, CountryTag, ReleaseReply, TransitReply};

use super::{Action, theme, widgets};
use crate::session::GameSession;

/// The tabs of the country panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CountryTab {
    #[default]
    Info,
    Diplomacy,
    /// Nothing yet.
    Blank,
}

impl CountryTab {
    pub const ALL: [CountryTab; 3] = [CountryTab::Info, CountryTab::Diplomacy, CountryTab::Blank];

    pub fn label(self) -> &'static str {
        match self {
            CountryTab::Info => "Info",
            CountryTab::Diplomacy => "Diplomacy",
            CountryTab::Blank => "\u{2014}",
        }
    }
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

/// The panel itself, drawn into the left side.
pub fn panel(
    ui: &mut egui::Ui,
    panel: &mut CountryPanel,
    session: &GameSession,
    country: CountryTag,
    width: f32,
    actions: &mut Vec<Action>,
) {
    egui::Panel::left("country panel")
        .exact_size(width)
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .inner_margin(egui::Margin::symmetric(16, 14))
                .stroke(egui::Stroke::new(1.0, theme::border())),
        )
        .show(ui, |ui| {
            let Some(found) = session.state.country(country) else {
                return;
            };
            ui.horizontal(|ui| {
                widgets::caption(ui, "COUNTRY");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        actions.push(Action::ClearSelection);
                    }
                });
            });
            ui.label(
                egui::RichText::new(&found.name)
                    .size(22.0)
                    .color(theme::text())
                    .strong(),
            );
            ui.add_space(2.0);
            tab_row(ui, panel);
            ui.add_space(2.0);
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("country", panel.tab.label()))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match panel.tab {
                        CountryTab::Info => info_tab(ui, session, country),
                        CountryTab::Diplomacy => {
                            diplomacy_tab(ui, panel, session, country, actions)
                        }
                        CountryTab::Blank => {
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("Nothing here yet.")
                                    .size(12.0)
                                    .color(theme::text_dim())
                                    .italics(),
                            );
                        }
                    }
                });
        });
}

fn tab_row(ui: &mut egui::Ui, panel: &mut CountryPanel) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let each = (ui.available_width() - 8.0) / 3.0;
        for tab in CountryTab::ALL {
            let active = panel.tab == tab;
            let button = egui::Button::new(egui::RichText::new(tab.label()).size(14.0).color(
                if active {
                    theme::background()
                } else if tab == CountryTab::Blank {
                    theme::text_dim()
                } else {
                    theme::text()
                },
            ))
            .fill(if active {
                theme::accent()
            } else {
                theme::panel_raised()
            })
            .stroke(egui::Stroke::new(1.0, theme::border()))
            .min_size(egui::vec2(each, 30.0));
            if ui.add(button).clicked() {
                panel.tab = tab;
            }
        }
    });
}

/// What is known of the country.
fn info_tab(ui: &mut egui::Ui, session: &GameSession, tag: CountryTag) {
    let Some(country) = session.state.country(tag) else {
        return;
    };
    ui.add_space(6.0);
    widgets::stat(ui, "Tag", tag.to_string());
    widgets::stat(ui, "People", super::format_population(country.population));
    let provinces = session
        .state
        .province_owners
        .iter()
        .filter(|owner| **owner == Some(tag))
        .count();
    widgets::stat(ui, "Provinces", provinces.to_string());
    if let Some(capital) = country.capital
        && let Some(name) = session.province_name(moc_map::ProvinceId(capital))
    {
        widgets::stat(ui, "Capital", name);
    }
    let capacity = country.market.trade_capacity_total();
    widgets::stat(
        ui,
        "Trade capacity",
        if capacity > 0.0 {
            format!("{capacity:.0} a week")
        } else {
            "none: no ports".to_owned()
        },
    );
    let (lent, borrowed) = session.state.diplomacy.lent(tag);
    if lent > 0.0 {
        widgets::stat(
            ui,
            "Lent to others",
            format!("{:.0}% of its ports", lent * 100.0),
        );
    }
    if borrowed > 0.0 {
        widgets::stat(
            ui,
            "Borrowed from others",
            format!("{:.0}% of their ports", borrowed * 100.0),
        );
    }
    // Who it is in trade: how it will answer.
    if session.state.ai_enabled && session.state.player != Some(tag) {
        let personality = crate::ai_trade::Personality::of(tag);
        ui.add_space(8.0);
        widgets::caption(ui, "IN TRADE IT");
        ui.label(
            egui::RichText::new(format!(
                "is {}: it {}.",
                personality.name(),
                personality.describe()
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
    widgets::caption(ui, "TRANSIT ACCESS");
    ui.label(
        egui::RichText::new(
            "A country with no ports can ask one that has them to carry its goods: a share of its trade capacity, \
             for a price every week.",
        )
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
        widgets::caption(ui, "RECENTLY");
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
            egui::RichText::new(format!(
                "{} has no ports, so it has no trade capacity to share.",
                session
                    .state
                    .country(other)
                    .map_or("They", |c| c.name.as_str())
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
                ui.label("Share of their trade capacity");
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
                egui::RichText::new(format!(
                    "{:.0} of the {total:.0} a week their ports make",
                    total * share / 100.0
                ))
                .size(12.0)
                .color(theme::text_dim()),
            );
            if edited_share && panel.request.is_none() {
                payment = fair_payment(total, share / 100.0);
            }
            ui.horizontal(|ui| {
                ui.label("You pay them");
                edited_payment = ui
                    .add(
                        egui::DragValue::new(&mut payment)
                            .range(0..=i64::MAX / 4)
                            .speed(5.0)
                            .suffix(" GSC a week"),
                    )
                    .changed();
            });
            let fair = fair_payment(total, share / 100.0);
            ui.label(
                egui::RichText::new(format!(
                    "A fair price would be about {fair} (a unit of capacity is worth {CAPACITY_VALUE:.0} a week)."
                ))
                .size(12.0)
                .color(theme::text_dim())
                .italics(),
            );
            ui.checkbox(
                &mut panel.restricted,
                "Under their trade restrictions",
            )
            .on_hover_text(
                "Your trade through their ports obeys their embargoes: you cannot trade with whoever they embargo. \
                 They will ask less, if they have embargoes to protect.",
            );
            if ui.button("Send the request").clicked() {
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
                format!("You use {name}'s ports")
            } else {
                format!("{name} uses your ports")
            };
            ui.label(
                egui::RichText::new(headline)
                    .size(13.0)
                    .color(theme::text())
                    .strong(),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{:.0}% of the ports ({:.0} a week) for {} GSC a week",
                    transit.share * 100.0,
                    transit.share * total,
                    transit.payment
                ))
                .size(13.0)
                .color(theme::text()),
            );
            ui.label(
                egui::RichText::new(if transit.restricted {
                    "Under the host's trade restrictions: its embargoes bind the trade that goes through its ports."
                } else {
                    "No trade restrictions: its embargoes do not bind the trade that goes through its ports."
                })
                .size(12.0)
                .color(theme::text_dim()),
            );
            if transit.is_active() {
                ui.label(
                    egui::RichText::new("In force.")
                        .size(12.0)
                        .color(theme::accent()),
                );
                if ui.button("End the agreement").clicked() {
                    actions.push(Action::TransitEnd(transit.id));
                }
            } else if transit.awaits(player) {
                ui.label(
                    egui::RichText::new(format!(
                        "{name} {} these terms: your answer.",
                        if transit.offered_by == other {
                            "offers"
                        } else {
                            "waits on"
                        }
                    ))
                    .size(12.0)
                    .color(theme::warn()),
                );
                ui.horizontal(|ui| {
                    if ui.button("Accept").clicked() {
                        actions.push(Action::TransitAnswer(transit.id, TransitReply::Accept));
                    }
                    if ui.button("Reject").clicked() {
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
                    ui.label("Or offer");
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
                                .suffix(" a week"),
                        )
                        .changed();
                    if ui.button("Counter").clicked() {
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
                    .checkbox(&mut restricted, "Under the host's trade restrictions")
                    .changed()
                {
                    panel.restricted_counters.insert(transit.id, restricted);
                }
                if changed {
                    panel.counters.insert(transit.id, (share, payment));
                }
            } else {
                ui.label(
                    egui::RichText::new(format!("Waiting for {name} to answer."))
                        .size(12.0)
                        .color(theme::text_dim())
                        .italics(),
                );
                if ui.button("Withdraw").clicked() {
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
            egui::RichText::new("Take charge of a country to treat with others.")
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
        widgets::caption(ui, "EMBARGOES");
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
                (true, true) => "both ways",
                (true, false) => {
                    if mine {
                        "you sell them nothing"
                    } else {
                        "they sell you nothing"
                    }
                }
                _ => {
                    if mine {
                        "you buy nothing from them"
                    } else {
                        "they buy nothing from you"
                    }
                }
            };
            ui.label(
                egui::RichText::new(format!(
                    "{} {name}: {how}",
                    if mine { "Yours on" } else { "Theirs on you:" }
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
            egui::RichText::new(
                "No agreements and no offers. Click another country on the map and open its Diplomacy tab to ask it for \
                 the use of its ports.",
            )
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
        widgets::caption(ui, "RECENTLY");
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
    widgets::caption(ui, "RELATIONS");
    let value = session.state.diplomacy.opinion(other, player);
    ui.label(
        egui::RichText::new(format!(
            "Their opinion of you: {} ({value:+.0})",
            describe_opinion(value)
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
        egui::RichText::new(
            "It moves slowly: a campaign to improve it gains a little over seven points a year, and what you do, an \
             embargo above all, moves it at once. It drifts back towards nothing by itself.",
        )
        .size(12.0)
        .color(theme::text_dim())
        .italics(),
    );
    let running = session.state.diplomacy.campaign_of(player, other);
    ui.horizontal(|ui| {
        for (kind, label) in [
            (Campaign::Improve, "Improve relations"),
            (Campaign::Worsen, "Worsen relations"),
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
        if running.is_some() && ui.button("Stop").clicked() {
            actions.push(Action::Campaign(other, None));
        }
    });
}

/// Why a country nobody plays laid an embargo, in words, if it said.
fn embargo_reason(session: &GameSession, embargo: &moc_core::Embargo) -> Option<String> {
    match embargo.reason {
        moc_core::EmbargoReason::Unstated => None,
        moc_core::EmbargoReason::Spite => {
            Some("Why: it thinks too ill of the other to trade.".to_owned())
        }
        moc_core::EmbargoReason::Leverage => {
            Some("Why: to press a country that leans on what it sells.".to_owned())
        }
        moc_core::EmbargoReason::Protect(good) => Some(format!(
            "Why: to protect its {} industry from the other's goods.",
            session
                .catalogue()
                .get(good)
                .map_or("own".to_owned(), |good| good.name.to_lowercase())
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
    widgets::caption(ui, "EMBARGO");
    let words = |embargo: &moc_core::Embargo, by_player: bool| -> String {
        match (embargo.to_them, embargo.from_them, by_player) {
            (true, true, true) => "You and they trade nothing with each other.".to_owned(),
            (true, true, false) => "They and you trade nothing with each other.".to_owned(),
            (true, false, true) => "You sell them nothing.".to_owned(),
            (false, true, true) => "You buy nothing from them.".to_owned(),
            (true, false, false) => "They sell you nothing.".to_owned(),
            (false, true, false) => "They buy nothing from you.".to_owned(),
            (false, false, _) => String::new(),
        }
    };
    let mine = session.state.diplomacy.embargo(player, other).copied();
    let theirs = session.state.diplomacy.embargo(other, player).copied();
    if let Some(embargo) = mine {
        ui.label(
            egui::RichText::new(format!("Your embargo: {}", words(&embargo, true)))
                .size(13.0)
                .color(theme::warn()),
        );
        if ui.button("Lift your embargo").clicked() {
            actions.push(Action::LiftEmbargo(other));
        }
        if theirs.is_some() {
            ui.label(
                egui::RichText::new("Theirs stands whatever you do: negotiate it below.")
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
                ui.checkbox(&mut panel.embargo_from, "They cannot trade to us");
                ui.checkbox(&mut panel.embargo_to, "We cannot trade to them");
                let hit = match (panel.embargo_from, panel.embargo_to) {
                    (true, true) => Some(EMBARGO_HIT_BOTH),
                    (false, false) => None,
                    _ => Some(EMBARGO_HIT),
                };
                ui.label(
                    egui::RichText::new(match hit {
                        Some(hit) => format!(
                            "Their opinion of you falls by {hit:.0} at once, and keeps falling while it stands."
                        ),
                        None => "Choose what the embargo stops.".to_owned(),
                    })
                    .size(12.0)
                    .color(theme::text_dim())
                    .italics(),
                );
                ui.add_enabled_ui(hit.is_some(), |ui| {
                    if ui.button("Impose an embargo").clicked() {
                        actions.push(Action::Embargo(other, panel.embargo_to, panel.embargo_from));
                    }
                });
            });
    }
    if let Some(embargo) = theirs {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Their embargo: {}", words(&embargo, false)))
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
                egui::RichText::new(
                    "Offer them money, once, and your word not to embargo them for a time. They may not talk at \
                     all while they think badly of you: win them round first.",
                )
                .size(12.0)
                .color(theme::text_dim())
                .italics(),
            );
            ui.horizontal(|ui| {
                ui.label("You pay");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut payment)
                            .range(0..=i64::MAX / 4)
                            .speed(25.0)
                            .suffix(" GSC"),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("And promise not to embargo them for");
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut months)
                            .range(0..=240)
                            .suffix(" months"),
                    )
                    .changed();
            });
            if ui.button("Negotiate the embargo").clicked() {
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
                format!("You ask {name} to lift its embargo")
            } else {
                format!("{name} asks you to lift your embargo")
            };
            ui.label(
                egui::RichText::new(headline)
                    .size(13.0)
                    .color(theme::text())
                    .strong(),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{} GSC once, and a promise of {} months not to embargo",
                    release.payment,
                    release.guarantee_days / MONTH
                ))
                .size(13.0)
                .color(theme::text()),
            );
            if release.awaits(player) {
                ui.horizontal(|ui| {
                    if ui.button("Accept").clicked() {
                        actions.push(Action::ReleaseAnswer(release.id, ReleaseReply::Accept));
                    }
                    if ui.button("Reject").clicked() {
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
                    ui.label("Or offer");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut payment)
                                .range(0..=i64::MAX / 4)
                                .speed(25.0)
                                .suffix(" GSC"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut months)
                                .range(0..=240)
                                .suffix(" months"),
                        )
                        .changed();
                    if ui.button("Counter").clicked() {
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
                    egui::RichText::new(format!("Waiting for {name} to answer."))
                        .size(12.0)
                        .color(theme::text_dim())
                        .italics(),
                );
                if ui.button("Withdraw").clicked() {
                    actions.push(Action::ReleaseEnd(release.id));
                }
            }
        });
    ui.add_space(4.0);
}
