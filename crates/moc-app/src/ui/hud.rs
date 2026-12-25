//! The in-game overlay: the top bar, the pause menu and the save dialog.

use moc_core::tr;
use moc_core::{Speed, save};
use moc_map::ProvinceId;

use super::buildings::{self, BuildingState};
use super::demography;
use super::icons::{self, Icon};
use super::{Action, format_population, kit, theme, widgets};
use crate::session::{GameSession, SelectionDetails};

/// Share of the window width the province sidebar takes.
const SIDEBAR_FRACTION: f32 = 0.26;

/// Bounds on that width, so the sidebar stays usable on a small window and
/// does not swallow an ultrawide one.
const SIDEBAR_MIN: f32 = 320.0;
const SIDEBAR_MAX: f32 = 480.0;

/// Transient state of the province sidebar.
///
/// Only the in-progress rename lives here. Everything the sidebar displays is
/// read from the session, so closing and reopening it shows current facts
/// rather than a stale snapshot.
#[derive(Debug, Default)]
pub struct Sidebar {
    /// The name being typed, and the province it belongs to. Holding the id
    /// means selecting a different province while renaming abandons the edit
    /// rather than silently applying it to the wrong province.
    editing: Option<(ProvinceId, String)>,
    /// Which tab the panel is showing.
    pub tab: SidebarTab,
    /// What the Buildings tab remembers.
    buildings: BuildingState,
    /// What has been typed into the lookup on the Stats tab.
    lookup: String,
    /// The panel a foreign country opens.
    pub country: super::country::CountryPanel,
}

/// The three tabs of the province panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SidebarTab {
    /// The quick view of the province and its state.
    #[default]
    Overview,
    /// What can be built here, and what is.
    Buildings,
    /// Everything known, in full, and a lookup for any other province.
    Stats,
}

impl SidebarTab {
    pub const ALL: [SidebarTab; 3] = [
        SidebarTab::Overview,
        SidebarTab::Buildings,
        SidebarTab::Stats,
    ];

    pub fn label(self) -> String {
        match self {
            SidebarTab::Overview => tr!("sidebar.tab.overview"),
            SidebarTab::Buildings => tr!("sidebar.tab.buildings"),
            SidebarTab::Stats => tr!("sidebar.tab.stats"),
        }
    }
}

impl Sidebar {
    /// Abandons any in-progress rename.
    pub fn cancel_edit(&mut self) {
        self.editing = None;
    }

    fn is_editing(&self, province: ProvinceId) -> bool {
        matches!(self.editing, Some((id, _)) if id == province)
    }
}

/// Which modal dialog is open over the world view, if any.
#[derive(Debug, Default, PartialEq)]
pub enum Dialog {
    #[default]
    None,
    /// The escape menu.
    Paused,
    /// Naming a save. Carries the text being edited; empty means the dialog
    /// has not prefilled it from the session yet.
    Save { name: String },
}

/// Draws the whole in-game overlay.
///
/// A thin dispatcher over each panel's own state, one parameter apiece rather
/// than a bundling struct — there is no shared behaviour between them for a
/// struct to earn its keep, so `too_many_arguments` is allowed rather than
/// worked around.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    session: &GameSession,
    dialog: &mut Dialog,
    sidebar: &mut Sidebar,
    tech_screen: &mut super::tech::TechScreen,
    console: &mut super::console::Console,
    bar: &mut super::commandbar::CommandBar,
    picker: &mut super::nation_picker::NationPicker,
    status: Option<&str>,
    actions: &mut Vec<Action>,
) {
    // Panels attach to the surrounding `Ui`; toasts and dialogs float above
    // everything and attach to the context.
    let ctx = ui.ctx().clone();

    top_bar(ui, session, dialog, picker, actions);
    // A foreign country has opened its own panel in the same place: the player's can wait.
    if session.foreign_selection().is_some() && bar.open == super::commandbar::Panel::Country {
        bar.close();
    }
    // Before the sidebar: the rail and anything it opens are side panels that run the height of the window, and
    // the bottom ones sit across their foot.
    super::commandbar::draw(
        ui,
        session,
        bar,
        tech_screen.open,
        sidebar.tab == SidebarTab::Buildings && session.selected_province().is_some(),
        actions,
    );
    // Before the sidebar and the tech screen: both of those are side panels
    // or a central panel too, and a `CentralPanel` — which the tech screen
    // is — must always be the last one added.
    super::console::draw(ui, console, actions);
    if let Some(country) = session.foreign_selection() {
        // Another country was clicked: its panel, not the province's.
        sidebar.cancel_edit();
        let width = sidebar_width(ui.max_rect().width());
        if super::country::panel(ui, &mut sidebar.country, session, country, width, actions) {
            actions.push(Action::ClearSelection);
        }
    } else if let Some(details) = session.selection_details() {
        province_sidebar(ui, sidebar, session, &details, actions);
    } else {
        // Nothing selected: drop any half-finished rename rather than having it
        // reappear against the next province clicked.
        sidebar.cancel_edit();
    }
    // What is lettered and drawn on the map itself, kept to the part of it that the panels leave free.
    if !tech_screen.open {
        let free = ui.available_rect_before_wrap();
        crate::culture_labels::draw(&ctx, session, free);
        crate::canal_marks::draw(&ctx, session, free);
        crate::pipeline_lines::draw(&ctx, session, free);
        super::canal_dig::map_card(&ctx, session, free, actions);
        super::exchanges::map_card(&ctx, session, free, actions);
    }
    // With every panel in, so the switcher sits in the middle of the map that is left.
    super::commandbar::floating(ui, session, bar, tech_screen.open, actions);
    super::tech::draw(ui, session, tech_screen, actions);
    // A campaign that has just opened: the player has yet to choose a nation.
    if session.choosing_nation {
        super::nation_picker::banner(&ctx, actions);
        super::nation_picker::list(&ctx, picker, session, actions);
        super::nation_picker::settings_window(&ctx, picker, session, actions);
    } else {
        picker.reset();
    }
    if let Some(message) = status {
        status_toast(&ctx, message);
    }
    match dialog {
        Dialog::None => {}
        Dialog::Paused => pause_menu(&ctx, dialog, actions),
        Dialog::Save { .. } => save_dialog(&ctx, session, dialog, actions),
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    session: &GameSession,
    dialog: &mut Dialog,
    picker: &mut super::nation_picker::NationPicker,
    actions: &mut Vec<Action>,
) {
    // Tall enough for the two-line readouts: a figure at 22pt over a line at 12pt, plus the frame's margins.
    egui::Panel::top("top bar")
        .exact_size(60.0)
        .frame(
            egui::Frame::new()
                .fill(theme::panel())
                .inner_margin(egui::Margin::symmetric(14, 6))
                .stroke(egui::Stroke::new(1.0, theme::border_strong())),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if kit::button_icon(ui, Icon::Menu, &tr!("hud.top_bar.menu_esc")).clicked() {
                    *dialog = Dialog::Paused;
                }
                bar_rule(ui);
                nation_readout(ui, session);
                // What the country has and which way it is going.
                if session.treasury_report().is_some() {
                    bar_rule(ui);
                    treasury_readout(ui, session);
                }
                if let Some(report) = session.construction_report() {
                    bar_rule(ui);
                    if construction_readout(ui, &report) {
                        actions.push(Action::OpenBudget);
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Furthest right, where it can be found: every country, searchable.
                    if session.choosing_nation {
                        super::nation_picker::button(ui, picker);
                        bar_rule(ui);
                    }
                    speed_controls(ui, session, actions);
                    bar_rule(ui);
                    date_readout(ui, session);
                });
            });
        });
}

/// A fine upright line between the top bar's readouts.
fn bar_rule(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 32.0), egui::Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0, theme::border()),
    );
    ui.add_space(6.0);
}

/// The treasury: the balance, and under it the week's surplus or deficit. Hovering shows where the money
/// came from and where it went. Nothing is drawn in an observer game, which has no treasury; returns whether
/// anything was.
fn treasury_readout(ui: &mut egui::Ui, session: &GameSession) -> bool {
    let Some(report) = session.treasury_report() else {
        return false;
    };
    let net = report.net();
    let colour = match net.0.cmp(&0) {
        std::cmp::Ordering::Greater => theme::good(),
        std::cmp::Ordering::Less => theme::danger(),
        std::cmp::Ordering::Equal => theme::text_dim(),
    };
    let sign = if net.0 > 0 { "+" } else { "" };
    let readout = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                egui::RichText::new(report.balance.to_string())
                    .font(theme::display(22.0))
                    .color(if report.balance.is_negative() {
                        theme::danger()
                    } else {
                        theme::accent_hi()
                    }),
            );
            ui.label(
                egui::RichText::new(tr!(
                    "hud.treasury_readout.sign_digits_week",
                    sign = sign,
                    digits = net.digits()
                ))
                .size(12.0)
                .color(colour),
            );
        })
        .response
        .interact(egui::Sense::hover());
    readout.on_hover_ui(|ui| treasury_breakdown(ui, &report));
    true
}

/// The country's construction labour, and under it what companies may use of it. Clicking it opens where that is
/// set; returns whether it was clicked.
fn construction_readout(ui: &mut egui::Ui, report: &crate::session::ConstructionReport) -> bool {
    let allowed = match report.national {
        moc_core::construction::Allotment::Share(share) => tr!(
            "hud.construction.companies_share",
            share = moc_core::i18n::number(f64::from(share * 100.0), 0)
        ),
        moc_core::construction::Allotment::Amount(amount) => tr!(
            "hud.construction.companies_amount",
            amount = moc_core::i18n::number(f64::from(amount), 0)
        ),
    };
    kit::readout_button(
        ui,
        &tr!(
            "hud.construction.labour",
            labour = moc_core::i18n::number(f64::from(report.labour), 0)
        ),
        &allowed,
        &tr!(
            "hud.construction.hover",
            sites = report.sites,
            companies = report.company_sites
        ),
    )
}

/// What the treasury's tooltip says: the balance, what came in and from where, what went out.
fn treasury_breakdown(ui: &mut egui::Ui, report: &crate::session::TreasuryReport) {
    use moc_core::Money;
    let net = report.net();
    ui.set_min_width(260.0);
    ui.label(
        egui::RichText::new(tr!("hud.treasury_breakdown.treasury"))
            .size(16.0)
            .strong(),
    );
    ui.label(tr!(
        "hud.treasury_breakdown.balance_treasury",
        balance = report.balance
    ));
    ui.label(
        egui::RichText::new(if net.0 >= 0 {
            tr!("hud.treasury_breakdown.surplus_net_week", net = net)
        } else {
            tr!("hud.treasury_breakdown.deficit_net_week", net = -net)
        })
        .color(if net.0 >= 0 {
            theme::good()
        } else {
            theme::danger()
        })
        .strong(),
    );
    ui.separator();

    let row = |ui: &mut egui::Ui, label: &str, amount: Money, colour: egui::Color32| {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(amount.digits()).color(colour));
            });
        });
    };

    ui.label(
        egui::RichText::new(tr!(
            "hud.treasury_breakdown.coming_income",
            income = report.income
        ))
        .color(theme::good())
        .strong(),
    );
    row(
        ui,
        &tr!("hud.treasury_breakdown.tax_wages"),
        report.wages,
        theme::text(),
    );
    row(
        ui,
        &tr!("hud.treasury_breakdown.tax_profit"),
        report.profits,
        theme::text(),
    );
    row(
        ui,
        &tr!("hud.treasury_breakdown.tax_companies"),
        report.company,
        theme::text(),
    );
    if report.share_trade.0 != 0 || report.dividends.0 != 0 {
        row(
            ui,
            &tr!("hud.treasury_breakdown.tax_shares"),
            report.share_trade,
            theme::text(),
        );
        row(
            ui,
            &tr!("hud.treasury_breakdown.dividends"),
            report.dividends,
            theme::text(),
        );
    }
    if !report.by_building.is_empty() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr!("hud.treasury_breakdown.paid_by")).color(theme::text_dim()),
        );
        for (building, amount) in &report.by_building {
            row(
                ui,
                &tr!("hud.treasury_breakdown.building", building = building),
                *amount,
                theme::text(),
            );
        }
    }
    if !report.by_province.is_empty() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr!(
                "hud.treasury_breakdown.raised_provinces_paying_province_s",
                provinces_paying = report.provinces_paying,
                value1 = if report.provinces_paying == 1 {
                    ""
                } else {
                    "s"
                }
            ))
            .color(theme::text_dim()),
        );
        for (province, amount) in &report.by_province {
            row(
                ui,
                &tr!("hud.treasury_breakdown.province", province = province),
                *amount,
                theme::text(),
            );
        }
        if report.provinces_paying > report.by_province.len() {
            ui.label(
                egui::RichText::new(tr!(
                    "hud.treasury_breakdown.by_province_more",
                    by_province = report.provinces_paying - report.by_province.len()
                ))
                .color(theme::text_dim()),
            );
        }
    }

    ui.separator();
    ui.label(
        egui::RichText::new(tr!(
            "hud.treasury_breakdown.going_out_expenses",
            expenses = report.expenses
        ))
        .color(if report.expenses.0 > 0 {
            theme::danger()
        } else {
            theme::text_dim()
        })
        .strong(),
    );
    if report.expenses.0 == 0 {
        ui.label(
            egui::RichText::new(tr!("hud.treasury_breakdown.nothing_spent_yet_no_upkeep"))
                .color(theme::text_dim()),
        );
    }
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(tr!("hud.treasury_breakdown.last_week_s_figures"))
            .size(11.0)
            .color(theme::text_dim()),
    );
}

fn nation_readout(ui: &mut egui::Ui, session: &GameSession) {
    match session.state.player_country() {
        Some(country) => {
            let [r, g, b] = country.color.0;
            // A colour swatch matching the country's map colour, so the top bar
            // and the political map agree at a glance.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
            ui.painter().rect(
                rect,
                egui::CornerRadius::same(4),
                theme::adapt(egui::Color32::from_rgb(r, g, b)),
                egui::Stroke::new(1.0, theme::border_strong()),
                egui::StrokeKind::Inside,
            );
            let growth = session.state.country_change(country.tag);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    egui::RichText::new(&country.name)
                        .font(theme::display(22.0))
                        .color(theme::text()),
                );
                ui.label(
                    egui::RichText::new(tr!(
                        "hud.nation_readout.population_people",
                        population = format_population(country.population)
                    ))
                    .size(12.0)
                    .color(theme::text_dim()),
                );
            })
            .response
            .on_hover_text(tr!(
                "hud.nation_readout.tag_population_population_new",
                tag = country.tag,
                population = format_population(country.population),
                value1 = if growth.measured {
                    tr!(
                        "hud.nation_readout.growth_a_year",
                        growth = demography::signed_percent(growth.growth_percent())
                    )
                } else {
                    String::new()
                }
            ));
        }
        None => {
            ui.label(
                egui::RichText::new(if session.choosing_nation {
                    tr!("hud.nation_readout.choose_your_nation")
                } else {
                    tr!("hud.nation_readout.observer")
                })
                .font(theme::display(20.0))
                .color(if session.choosing_nation {
                    theme::accent()
                } else {
                    theme::text_dim()
                }),
            );
        }
    }
}

fn date_readout(ui: &mut egui::Ui, session: &GameSession) {
    let date = session.state.date;
    // Right-aligned: this sits in a right-to-left row, where a plain column would claim the whole width left over
    // and put the date at the far end of it.
    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
        // The two lines are one readout, so they sit tight against each other
        // rather than taking the default gap between separate widgets.
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            egui::RichText::new(moc_core::i18n::date_long(date))
                .font(theme::display(22.0))
                .color(theme::text()),
        );
        ui.label(
            egui::RichText::new(if session.state.is_finished() {
                tr!("hud.date_readout.campaign_ended")
            } else {
                super::format_playtime(session.state.days_elapsed)
            })
            .size(12.0)
            .color(theme::text_dim()),
        );
    });
}

/// Pause, and the five speeds, as a row of cells. Laid out right to left, so the row reads
/// pause, 1, 2, 3, 4, 5 on screen.
fn speed_controls(ui: &mut egui::Ui, session: &GameSession, actions: &mut Vec<Action>) {
    let clock = &session.state.clock;
    ui.spacing_mut().item_spacing.x = 3.0;

    // Highest speed on the right, matching the direction the numbers run.
    for level in (1..=5u8).rev() {
        let speed = Speed::from_level(level);
        let active = !clock.is_paused() && clock.speed() == speed;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 32.0), egui::Sense::click());
        let hovered = response.hovered();
        ui.painter().rect(
            rect,
            egui::CornerRadius::same(theme::rounding()),
            if active {
                theme::accent()
            } else if hovered {
                theme::panel_raised().lerp_to_gamma(theme::accent(), 0.2)
            } else {
                theme::panel_raised()
            },
            egui::Stroke::new(
                1.0,
                if active {
                    theme::accent_hi()
                } else {
                    theme::border()
                },
            ),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            level.to_string(),
            theme::strong(15.0),
            if active {
                theme::on_accent()
            } else if hovered {
                theme::text()
            } else {
                theme::text_dim()
            },
        );
        if response
            .on_hover_text(tr!("hud.speed_controls.speed_level", level = level))
            .clicked()
        {
            actions.push(Action::SetSpeed(speed));
        }
    }

    // Pause is lit while the clock is stopped, so a held game is never mistaken for a slow one.
    let paused = clock.is_paused();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(38.0, 32.0), egui::Sense::click());
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(theme::rounding()),
        if paused {
            theme::warn()
        } else if response.hovered() {
            theme::panel_raised().lerp_to_gamma(theme::accent(), 0.2)
        } else {
            theme::panel_raised()
        },
        egui::Stroke::new(
            1.0,
            if paused {
                theme::warn()
            } else {
                theme::border()
            },
        ),
        egui::StrokeKind::Inside,
    );
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)),
        if paused { Icon::Play } else { Icon::Pause },
        if paused {
            theme::on_accent()
        } else {
            theme::text()
        },
    );
    if response
        .on_hover_text(if paused {
            tr!("hud.speed_controls.resume_space")
        } else {
            tr!("hud.speed_controls.pause_space")
        })
        .clicked()
    {
        actions.push(Action::TogglePause);
    }
}

/// The province sidebar: the name and everything known about the selection.
///
/// A panel rather than a floating window, so it claims its own space and the
/// map is never hidden behind something the player has to move out of the way.
fn province_sidebar(
    ui: &mut egui::Ui,
    sidebar: &mut Sidebar,
    session: &GameSession,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    // The root `Ui` still spans the full window width here — the top bar only
    // claimed height from it — so this is the window's width, not what is left.
    let width = sidebar_width(ui.max_rect().width());

    egui::Panel::left("province sidebar")
        .exact_size(width)
        .frame(kit::panel_frame())
        .show(ui, |ui| {
            // A building's page takes the place of the header and tabs: it is one level
            // down, and the back bar is the way up.
            let page = (sidebar.tab == SidebarTab::Buildings)
                .then(|| sidebar.buildings.open())
                .flatten();
            if page.is_some() {
                match buildings::back_bar(ui, &mut sidebar.buildings, details.name) {
                    buildings::BackTo::Overview => sidebar.tab = SidebarTab::Overview,
                    buildings::BackTo::List | buildings::BackTo::Stay => {}
                }
                ui.add_space(4.0);
            } else {
                sidebar_header(ui, sidebar, details, actions);
                ui.add_space(2.0);
                tab_row(ui, sidebar);
                ui.add_space(2.0);
            }

            // The scrollbar takes a gutter of its own, so the figures at the right
            // edge are never underneath it.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt(("sidebar", sidebar.tab.label(), page.is_some()))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match sidebar.tab {
                        SidebarTab::Overview => overview_tab(ui, details),
                        SidebarTab::Buildings if page.is_some() => {
                            buildings::page(ui, session, &mut sidebar.buildings, actions, details);
                        }
                        SidebarTab::Buildings => {
                            buildings::tab(ui, session, &mut sidebar.buildings, details, actions);
                        }
                        SidebarTab::Stats => {
                            stats_tab(ui, &mut sidebar.lookup, session, details, actions);
                        }
                    }
                });
        });
}

/// How wide the sidebar should be for a given window width.
fn sidebar_width(window_width: f32) -> f32 {
    (window_width * SIDEBAR_FRACTION).clamp(SIDEBAR_MIN, SIDEBAR_MAX)
}

/// The name, where it is, what it is, and the close button.
fn sidebar_header(
    ui: &mut egui::Ui,
    sidebar: &mut Sidebar,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(if details.is_water {
                tr!("hud.sidebar_header.water")
            } else {
                tr!("hud.sidebar_header.province")
            })
            .font(theme::strong(12.0))
            .color(theme::accent()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::button_icon(
                ui,
                Icon::Close,
                &tr!("hud.sidebar_header.close_province_panel"),
            )
            .clicked()
            {
                actions.push(Action::ClearSelection);
            }
        });
    });

    if sidebar.is_editing(details.province) {
        rename_editor(ui, sidebar, details, actions);
        return;
    }

    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(details.name)
                .font(theme::display(27.0))
                .color(theme::text()),
        );
        if ui
            .add_sized(
                [64.0, 24.0],
                egui::Button::new(tr!("hud.sidebar_header.rename")),
            )
            .on_hover_text(tr!("hud.sidebar_header.give_this_province_name_this"))
            .clicked()
        {
            sidebar.editing = Some((details.province, details.name.to_owned()));
        }
    });

    if details.renamed {
        ui.label(
            egui::RichText::new(tr!(
                "hud.sidebar_header.renamed_this_campaign_was_original",
                original = details.original
            ))
            .size(12.0)
            .color(theme::text_dim())
            .italics(),
        );
    }

    // Where it is: the country in its own colour, then the state it is in.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(color) = details.country_color {
            widgets::dot(ui, widgets::rgb(color));
        }
        let place = match details.country {
            Some(country) => tr!(
                "hud.sidebar_header.country_state_region",
                country = country,
                state = details.state,
                region = details.region
            ),
            None => format!("{}  ·  {}", details.state, details.region),
        };
        widgets::caption(ui, place);
    });

    // What kind of place it is, at a glance.
    ui.horizontal_wrapped(|ui| {
        let industry = &details.industry;
        match (industry.country_capital, industry.state_capital) {
            (true, _) => widgets::chip(
                ui,
                &tr!("hud.sidebar_header.national_capital"),
                theme::accent(),
            ),
            (false, true) => widgets::chip(
                ui,
                &tr!("hud.sidebar_header.state_capital"),
                theme::accent(),
            ),
            _ => {}
        }
        if !details.is_water {
            if industry.pools.marine_space > 0 {
                widgets::chip(ui, &tr!("hud.sidebar_header.coastal"), theme::info());
            }
            if !industry.climate.is_empty() {
                widgets::chip(
                    ui,
                    &tr!(
                        "hud.sidebar_header.climate_b7",
                        value1 = industry.climate.replace(' ', " \u{b7} ") // no-tr: a joiner
                    ),
                    theme::text_dim(),
                );
            }
        }
        if details.work.uncontacted > 0 {
            widgets::chip(
                ui,
                &tr!("hud.sidebar_header.uncontacted_people"),
                theme::warn(),
            );
        }
    });
    kit::rule(ui);
}

/// The name field shown while renaming.
fn rename_editor(
    ui: &mut egui::Ui,
    sidebar: &mut Sidebar,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    let Some((province, text)) = sidebar.editing.as_mut() else {
        return;
    };
    let province = *province;

    let field = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .font(egui::FontId::proportional(22.0))
            .hint_text(tr!("hud.rename_editor.province_name")),
    );
    // Focus the field the moment the editor opens, but only while nothing else
    // holds focus, or it would fight the buttons below for it.
    if ui.memory(|memory| memory.focused().is_none()) {
        field.request_focus();
    }

    let submitted = ui.input(|input| input.key_pressed(egui::Key::Enter));
    let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));

    let mut finish = None;
    ui.horizontal(|ui| {
        if ui.button(tr!("hud.rename_editor.save")).clicked() || submitted {
            finish = Some(Some(text.clone()));
        }
        if ui.button(tr!("hud.rename_editor.cancel")).clicked() || cancelled {
            finish = Some(None);
        }
        // Only offered once a rename exists, so it is never a no-op button.
        if details.renamed
            && ui
                .button(tr!("hud.rename_editor.reset"))
                .on_hover_text(tr!("hud.rename_editor.restore_map_s_own_name"))
                .clicked()
        {
            finish = Some(Some(String::new()));
        }
    });

    if let Some(outcome) = finish {
        if let Some(name) = outcome {
            actions.push(Action::RenameProvince(province, name));
        }
        sidebar.editing = None;
    }
}

/// The tabs under the name.
fn tab_row(ui: &mut egui::Ui, sidebar: &mut Sidebar) {
    let tab_names: Vec<String> = SidebarTab::ALL.iter().map(|tab| tab.label()).collect();
    let labels: Vec<&str> = tab_names.iter().map(String::as_str).collect();
    let mut index = SidebarTab::ALL
        .iter()
        .position(|tab| *tab == sidebar.tab)
        .unwrap_or(0);
    if kit::tabs(ui, &mut index, &labels) {
        sidebar.tab = SidebarTab::ALL[index];
    }
}

/// The quick view: the headline figure, then a short section for each kind of fact.
fn overview_tab(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    population_card(ui, details);
    ui.add_space(6.0);
    demography::growth_card(ui, &details.growth);

    // The state this province is part of: where it stands among its neighbours.
    widgets::section(ui, "state", &tr!("hud.overview_tab.state"), true, |ui| {
        widgets::stat(ui, &tr!("hud.overview_tab.state_2"), details.state);
        if details.population.state > 0 {
            widgets::stat(
                ui,
                &tr!("hud.overview_tab.people_state"),
                format_population(details.population.state),
            );
        }
        if let Some(country) = details.country {
            widgets::stat(ui, &tr!("hud.overview_tab.country"), country);
        }
        widgets::stat(ui, &tr!("hud.overview_tab.region"), details.region);
    });

    if details.population.province > 0 {
        widgets::section(ui, "people", &tr!("hud.overview_tab.people"), true, |ui| {
            cultures(ui, details, 5)
        });
        widgets::section(
            ui,
            "schooling",
            &tr!("hud.overview_tab.schooling"),
            true,
            |ui| {
                schooling(ui, details, false);
            },
        );
        widgets::section(ui, "work", &tr!("hud.overview_tab.work"), true, |ui| {
            work(ui, details)
        });
    }
    widgets::section(
        ui,
        "land",
        &tr!("hud.overview_tab.land_resources"),
        true,
        |ui| {
            land(ui, details);
        },
    );
}

/// The deep view: every figure in full, and a lookup for any other province at the end.
fn stats_tab(
    ui: &mut egui::Ui,
    lookup_text: &mut String,
    session: &GameSession,
    details: &SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    let people = details.population;
    widgets::section(
        ui,
        "s-pop",
        &tr!("hud.stats_tab.population_context"),
        true,
        |ui| {
            widgets::stat(
                ui,
                &tr!("hud.stats_tab.this_province"),
                format_population(people.province),
            );
            for (name, whole) in [
                (details.state, Some(people.state)),
                (
                    details.country.unwrap_or(&tr!("hud.stats_tab.its_country")),
                    people.country,
                ),
                (details.region, Some(people.region)),
                (&details.continent, Some(people.continent)),
                (&tr!("hud.stats_tab.world"), Some(people.world)),
            ] {
                if let Some(whole) = whole.filter(|whole| *whole > 0) {
                    widgets::stat(
                        ui,
                        &tr!(
                            "hud.stats_tab.f64_name",
                            value1 = percentage(people.province as f64 / whole as f64 * 100.0),
                            name = name
                        ),
                        format_population(whole),
                    );
                }
            }
        },
    );
    widgets::section(
        ui,
        "s-growth",
        &tr!("hud.stats_tab.population_change"),
        true,
        |ui| {
            demography::detail(ui, &details.growth, details.vitals.as_ref());
        },
    );
    if people.province > 0 {
        widgets::section(
            ui,
            "s-people",
            &tr!("hud.stats_tab.every_people"),
            true,
            |ui| {
                cultures(ui, details, usize::MAX);
            },
        );
        widgets::section(
            ui,
            "s-lang",
            &tr!("hud.stats_tab.every_language"),
            true,
            |ui| {
                let total = people.province.max(1) as f64;
                for share in &details.languages {
                    ui.horizontal(|ui| {
                        widgets::dot(
                            ui,
                            if share.placeholder {
                                theme::text_dim()
                            } else {
                                widgets::rgb(share.color)
                            },
                        );
                        ui.label(egui::RichText::new(&share.name).size(13.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(percentage(
                                    share.people as f64 / total * 100.0,
                                ))
                                .size(13.5)
                                .strong(),
                            );
                            ui.label(
                                egui::RichText::new(format_population(share.people))
                                    .size(12.0)
                                    .color(theme::text_dim()),
                            );
                        });
                    });
                }
            },
        );
        widgets::section(
            ui,
            "s-school",
            &tr!("hud.stats_tab.schooling_detail"),
            true,
            |ui| {
                schooling(ui, details, true);
            },
        );
        widgets::section(
            ui,
            "s-work",
            &tr!("hud.stats_tab.work_detail"),
            true,
            |ui| work(ui, details),
        );
    }
    widgets::section(
        ui,
        "s-land",
        &tr!("hud.stats_tab.land_resources"),
        true,
        |ui| {
            land(ui, details);
        },
    );
    widgets::section(ui, "s-place", &tr!("hud.stats_tab.geography"), true, |ui| {
        place(ui, details)
    });
    widgets::section(
        ui,
        "s-lookup",
        &tr!("hud.stats_tab.look_up_province"),
        true,
        |ui| {
            lookup(ui, lookup_text, session, actions);
        },
    );
}

/// A box to type a province's name into, and the provinces that match: pick one to go there.
fn lookup(ui: &mut egui::Ui, text: &mut String, session: &GameSession, actions: &mut Vec<Action>) {
    ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .hint_text(tr!("hud.lookup.type_province_s_name")),
    );
    let query = text.trim();
    if query.chars().count() < 2 {
        widgets::caption(ui, &tr!("hud.lookup.two_letters_or_more"));
        return;
    }
    let hits = session.search_provinces(query, 10);
    if hits.is_empty() {
        widgets::caption(ui, &tr!("hud.lookup.no_province_by_that_name"));
        return;
    }
    for hit in hits {
        let response = ui
            .add(
                egui::Button::new(egui::RichText::new(&hit.name).size(14.0))
                    .fill(theme::panel_raised())
                    .min_size(egui::vec2(ui.available_width(), 28.0)),
            )
            .on_hover_text(tr!("hud.lookup.select_it_go_there"));
        let detail = match &hit.country {
            Some(country) => tr!(
                "hud.lookup.state_country",
                state = hit.state,
                country = country
            ),
            None => hit.state.clone(),
        };
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            widgets::caption(
                ui,
                tr!(
                    "hud.lookup.detail_population_people",
                    detail = detail,
                    population = format_population(hit.population)
                ),
            );
        });
        if response.clicked() {
            actions.push(Action::SelectProvince(hit.id));
        }
    }
}

/// The headline: how many people, and how much of the state and the country they are.
///
/// A bare head-count says little; shown as a share of its state and country it tells a
/// player whether they have clicked on a backwater or on the province the whole country
/// hangs off. The rest of the ladder (region, continent, world) is in the tooltip.
fn population_card(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    let people = details.population;
    let response = egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::caption(ui, &tr!("hud.population_card.heading"));
            ui.label(
                egui::RichText::new(format_population(people.province))
                    .size(32.0)
                    .color(theme::text())
                    .strong(),
            );
            if people.province == 0 {
                widgets::caption(
                    ui,
                    if details.is_water {
                        tr!("hud.population_card.nobody_lives_at_sea")
                    } else {
                        tr!("hud.population_card.uninhabited_this_map")
                    },
                );
                return;
            }
            let mut shares = Vec::new();
            if people.state > 0 {
                shares.push(tr!(
                    "hud.population_card.f64_state",
                    value1 = percentage(people.province as f64 / people.state as f64 * 100.0),
                    state = details.state
                ));
            }
            if let Some(total) = people.country.filter(|total| *total > 0) {
                shares.push(tr!(
                    "hud.population_card.f64_country",
                    value1 = percentage(people.province as f64 / total as f64 * 100.0),
                    country = details
                        .country
                        .map_or_else(|| tr!("hud.population_card.its_country"), str::to_owned)
                ));
            }
            if !shares.is_empty() {
                widgets::caption(ui, shares.join("  ·  "));
            }
        })
        .response;
    if people.province > 0 {
        response.on_hover_ui(|ui| {
            ui.label(
                egui::RichText::new(tr!("hud.population_card.share"))
                    .size(13.0)
                    .color(theme::accent()),
            );
            for (name, whole) in [
                (details.state, Some(people.state)),
                (
                    details
                        .country
                        .unwrap_or(&tr!("hud.population_card.its_country_2")),
                    people.country,
                ),
                (details.region, Some(people.region)),
                (&details.continent, Some(people.continent)),
                (&tr!("hud.population_card.world"), Some(people.world)),
            ] {
                if let Some(whole) = whole.filter(|whole| *whole > 0) {
                    widgets::stat(
                        ui,
                        &tr!(
                            "hud.population_card.f64_name",
                            value1 = percentage(people.province as f64 / whole as f64 * 100.0),
                            name = name
                        ),
                        format_population(whole),
                    );
                }
            }
        });
    }
}

/// Who lives here: a bar of the peoples in their map colours, then each, then what they speak.
///
/// At the state's grain, because that is where the distribution is authored: a hundred
/// Miami in Indiana are a fact about Indiana, and putting them in one township would be
/// inventing detail the file does not have.
fn cultures(ui: &mut egui::Ui, details: &SelectionDetails<'_>, shown: usize) {
    let total = details.population.province.max(1) as f32;
    let color_of = |placeholder: bool, color: moc_core::Color| {
        if placeholder {
            theme::text_dim()
        } else {
            widgets::rgb(color)
        }
    };
    let parts: Vec<(f32, egui::Color32)> = details
        .cultures
        .iter()
        .map(|share| {
            (
                share.people as f32,
                color_of(share.placeholder, share.color),
            )
        })
        .collect();
    widgets::split_bar(ui, &parts);
    ui.add_space(4.0);

    for share in details.cultures.iter().take(shown) {
        ui.horizontal(|ui| {
            widgets::dot(ui, color_of(share.placeholder, share.color));
            ui.label(
                egui::RichText::new(&share.name)
                    .size(13.5)
                    // The placeholder is dimmed and named for what it is, so
                    // nobody mistakes "Unwritten" for a people.
                    .color(if share.placeholder {
                        theme::text_dim()
                    } else {
                        theme::text()
                    }),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(percentage(share.people as f64 / total as f64 * 100.0))
                        .size(13.5)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(format_population(share.people))
                        .size(12.0)
                        .color(theme::text_dim()),
                );
            });
        });
    }
    if details.cultures.len() > shown {
        let rest: u64 = details.cultures[shown..]
            .iter()
            .map(|share| share.people)
            .sum();
        widgets::caption(
            ui,
            tr!(
                "hud.cultures.shown_smaller_peoples_rest_people",
                shown = details.cultures.len() - shown,
                rest = format_population(rest)
            ),
        );
    }

    // What they speak is not the same list as who they are: the province's Cherokee may be
    // mostly English-speaking, and the Mexican Americans of one county speak more Spanish
    // than those of the next.
    if !details.languages.is_empty() {
        ui.add_space(6.0);
        widgets::caption(ui, &tr!("hud.languages.heading"));
        ui.horizontal_wrapped(|ui| {
            for share in details.languages.iter().take(6) {
                let color = if share.placeholder {
                    theme::text_dim()
                } else {
                    widgets::rgb(share.color)
                };
                widgets::chip(
                    ui,
                    &format!(
                        "{} {}",
                        share.name,
                        percentage(share.people as f64 / total as f64 * 100.0)
                    ),
                    color,
                );
            }
        });
    }
}

/// How far through school the people are, in the same colours as the schooling maps.
fn schooling(ui: &mut egui::Ui, details: &SelectionDetails<'_>, detailed: bool) {
    let Some(schooling) = &details.schooling else {
        widgets::caption(ui, &tr!("hud.schooling.nobody_here_has_been_counted"));
        return;
    };
    let level_color =
        |level: moc_core::Level| widgets::rgb(crate::session::schooling_color(level, 1.0));
    let parts: Vec<(f32, egui::Color32)> = moc_core::Level::ALL
        .iter()
        .map(|level| (schooling.share[level.index()] as f32, level_color(*level)))
        .collect();
    widgets::split_bar(ui, &parts);
    ui.add_space(4.0);
    for level in moc_core::Level::ALL {
        let share = schooling.share[level.index()];
        ui.horizontal(|ui| {
            widgets::dot(ui, level_color(level));
            ui.label(egui::RichText::new(level.name()).size(13.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(percentage(share * 100.0))
                        .size(13.5)
                        .strong(),
                );
                if detailed {
                    ui.label(
                        egui::RichText::new(format_population(
                            (share * details.population.province as f64).round() as u64,
                        ))
                        .size(12.0)
                        .color(theme::text_dim()),
                    );
                }
            });
        });
    }
    for school in &schooling.schools {
        ui.add_space(2.0);
        widgets::caption(
            ui,
            tr!(
                "hud.schooling.level_school_u64_students_u643",
                level = school.level.name(),
                value1 = format_population(school.students.round() as u64),
                value2 = format_population(school.teachers.round() as u64),
                value3 = format_population(school.required.round() as u64),
                efficiency = moc_core::i18n::number((school.efficiency * 100.0) as f64, 0)
            ),
        );
    }
}

/// Jobs, and the people who are outside them.
fn work(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    let work = &details.work;
    let mut said = false;
    if work.jobs > 0.0 {
        said = true;
        let filled = (work.workers / work.jobs) as f32;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr!("hud.work.jobs_filled")).size(13.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(tr!(
                        "hud.work.u64_u642",
                        value1 = format_population(work.workers.round() as u64),
                        value2 = format_population(work.jobs.round() as u64)
                    ))
                    .size(13.5)
                    .strong(),
                );
            });
        });
        widgets::meter(
            ui,
            filled,
            if filled < 0.5 {
                theme::warn()
            } else {
                theme::good()
            },
        );
        ui.add_space(4.0);
    }
    // Homesteads are not built or pulled down; they are where self-sufficient people
    // with no job are working their own land.
    if work.self_sufficient > 0.0005 {
        said = true;
        let on_homesteads = work.homesteaders.round() as u64;
        widgets::stat(
            ui,
            &tr!("hud.work.self_sufficient"),
            if on_homesteads > 0 {
                tr!(
                    "hud.work.self_sufficient_people_homesteads_homesteads",
                    self_sufficient =
                        moc_core::i18n::number((work.self_sufficient * 100.0) as f64, 0),
                    on_homesteads = format_population(on_homesteads)
                )
            } else {
                tr!(
                    "hud.work.self_sufficient_people",
                    self_sufficient =
                        moc_core::i18n::number((work.self_sufficient * 100.0) as f64, 0)
                )
            },
        );
    }
    if work.semicontacted > 0 {
        said = true;
        widgets::stat(
            ui,
            &tr!("hud.work.semi_contacted"),
            format_population(u64::from(work.semicontacted)),
        );
        widgets::caption(ui, &tr!("hud.work.self_sufficient_they_sell_what"));
    }
    if work.uncontacted > 0 {
        said = true;
        widgets::stat(
            ui,
            &tr!("hud.work.uncontacted"),
            format_population(u64::from(work.uncontacted)),
        );
        widgets::caption(ui, &tr!("hud.work.self_sufficient_outside_economy"));
    }
    if !said {
        widgets::caption(ui, &tr!("hud.work.no_jobs_here_yet_build"));
    }
}

/// What the ground gives and how much of it is in use.
///
/// The pools shown are the *holding's* — this province's state as held by whoever holds
/// this province — rather than the state's whole endowment. In an undivided state the two
/// are the same; in a divided one, showing the state's total would be showing a player
/// capacity that belongs to somebody else.
fn land(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    let industry = &details.industry;
    let pool = |ui: &mut egui::Ui, label: &str, used: u32, total: u32, empty: &str| {
        if total == 0 {
            widgets::stat(ui, label, empty);
            return;
        }
        let fraction = used as f32 / total as f32;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(label).size(13.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(tr!(
                        "hud.land.used_total_used",
                        used = used,
                        total = total
                    ))
                    .size(13.0)
                    .color(theme::text_dim()),
                );
            });
        });
        widgets::meter(ui, fraction, widgets::fill_color(fraction));
        ui.add_space(3.0);
    };
    pool(
        ui,
        &tr!("hud.land.farmland"),
        industry.land_used,
        industry.pools.productive_land,
        &tr!("hud.land.none"),
    );
    pool(
        ui,
        &tr!("hud.land.coast"),
        industry.marine_used,
        industry.pools.marine_space,
        &tr!("hud.land.landlocked"),
    );
    pool(
        ui,
        &tr!("hud.land.wild_country"),
        industry.wilderness_used,
        industry.pools.wilderness,
        &tr!("hud.land.none"),
    );
    let camps = industry
        .standing
        .iter()
        .find(|(kind, _)| *kind == moc_core::Building::LumberCamp)
        .map_or(0, |(_, count)| *count);
    pool(
        ui,
        &tr!("hud.land.forest"),
        camps,
        industry.pools.forest,
        &tr!("hud.land.none"),
    );

    // What has been used up.
    for (name, level) in &industry.stocks {
        let color = if *level < 0.25 {
            theme::danger()
        } else {
            theme::warn()
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!("hud.land.name_left", name = name))
                    .size(13.5)
                    .color(color),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(percentage(f64::from(*level) * 100.0))
                        .size(13.5)
                        .color(color)
                        .strong(),
                );
            });
        });
        widgets::meter(ui, *level, color);
        ui.add_space(3.0);
    }

    if industry.crops > 0 || industry.pastures > 0 {
        widgets::caption(
            ui,
            tr!(
                "hud.land.can_grow_crops_crops_keep",
                crops = industry.crops,
                pastures = industry.pastures
            ),
        );
    }

    ui.add_space(6.0);
    widgets::caption(ui, &tr!("hud.land.under_ground"));
    if industry.deposits.is_empty() {
        widgets::caption(ui, &tr!("hud.land.nothing_worth_digging"));
    }
    for (good, size, access) in &industry.deposits {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(pretty(good)).size(13.5));
            // How it lies decides which mine can work it, so it is worth saying.
            match access.as_str() {
                "surface" => widgets::chip(ui, &tr!("hud.deposit.surface"), theme::info()),
                "underground" => widgets::chip(ui, &tr!("hud.deposit.underground"), theme::info()),
                _ => {}
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // A pip for each unit of size: how many mines it can feed.
                widgets::pips(ui, usize::from(*size).min(10), theme::accent());
            });
        });
    }
}

/// The facts that are rarely wanted, folded away by default.
fn place(ui: &mut egui::Ui, details: &SelectionDetails<'_>) {
    widgets::stat(ui, &tr!("hud.place.state"), details.state);
    widgets::stat(ui, &tr!("hud.place.region"), details.region);
    widgets::stat(ui, &tr!("hud.place.continent"), &details.continent);
    if let Some(country) = details.country {
        widgets::stat(ui, &tr!("hud.place.country"), country);
    }
    widgets::stat(
        ui,
        &tr!("hud.place.terrain"),
        if details.is_water {
            tr!("hud.place.water")
        } else {
            tr!("hud.place.land")
        },
    );
    widgets::stat(
        ui,
        &tr!("hud.place.position"),
        format!("{:.2}°, {:.2}°", details.center[1], details.center[0]),
    );
    widgets::stat(
        ui,
        &tr!("hud.place.borders"),
        details.neighbours.to_string(),
    );
}

/// Turns a good's key into something readable, for a panel that has no
/// catalogue to look the display name up in.
fn pretty(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for (index, word) in key.split('_').enumerate() {
        if index > 0 {
            out.push(' ');
        }
        let mut characters = word.chars();
        if let Some(first) = characters.next() {
            out.extend(first.to_uppercase());
            out.push_str(characters.as_str());
        }
    }
    out
}

/// Formats a percentage with enough digits to stay meaningful.
///
/// A province is often a thousandth of its continent, so a fixed one decimal
/// place would render most of this panel as `0.0%`.
fn percentage(value: f64) -> String {
    match value {
        value if value >= 10.0 => format!("{value:.0}%"),
        value if value >= 1.0 => format!("{value:.1}%"),
        value if value >= 0.01 => format!("{value:.2}%"),
        value if value > 0.0 => "<0.01%".to_owned(),
        _ => "0%".to_owned(),
    }
}

fn status_toast(ctx: &egui::Context, message: &str) {
    egui::Area::new(egui::Id::new("status toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -72.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::panel_raised())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(message).size(15.0));
                });
        });
}

fn pause_menu(ctx: &egui::Context, dialog: &mut Dialog, actions: &mut Vec<Action>) {
    let mut close = false;

    egui::Window::new(tr!("hud.pause_menu.menu"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(240.0);
            ui.vertical_centered_justified(|ui| {
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(tr!("hud.pause_menu.resume")),
                    )
                    .clicked()
                {
                    close = true;
                }
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(tr!("hud.pause_menu.save_game")),
                    )
                    .clicked()
                {
                    // An empty name means "prefill from the session", which the
                    // save dialog does on its first draw.
                    *dialog = Dialog::Save {
                        name: String::new(),
                    };
                }
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(tr!("hud.pause_menu.load_game")),
                    )
                    .clicked()
                {
                    actions.push(Action::ShowLoadGame);
                }
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(tr!("hud.pause_menu.settings")),
                    )
                    .clicked()
                {
                    actions.push(Action::ToggleSettings);
                }
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(
                            egui::RichText::new(tr!("hud.pause_menu.abandon_campaign"))
                                .color(theme::danger()),
                        ),
                    )
                    .on_hover_text(tr!("hud.pause_menu.return_main_menu_unsaved_progress"))
                    .clicked()
                {
                    actions.push(Action::AbandonGame);
                }
                if ui
                    .add_sized(
                        [220.0, 38.0],
                        egui::Button::new(tr!("hud.pause_menu.quit_desktop")),
                    )
                    .clicked()
                {
                    actions.push(Action::Quit);
                }
            });
        });

    if close {
        *dialog = Dialog::None;
    }
}

fn save_dialog(
    ctx: &egui::Context,
    session: &GameSession,
    dialog: &mut Dialog,
    actions: &mut Vec<Action>,
) {
    let Dialog::Save { name } = dialog else {
        return;
    };
    // The pause menu opens this with an empty name; fill it in on first draw so
    // the dialog does not need to know the session.
    if name.is_empty() {
        *name = session.save_name.clone();
    }

    let mut submit = false;
    let mut cancel = false;

    egui::Window::new(tr!("hud.save_dialog.save_campaign"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label(tr!("hud.save_dialog.save_name"));
            let field = ui.add(
                egui::TextEdit::singleline(name)
                    .desired_width(f32::INFINITY)
                    .hint_text(tr!("hud.save_dialog.campaign_name")),
            );
            // Focus the field when the dialog opens, but only while nothing
            // else holds focus — re-requesting it every frame would fight the
            // buttons for it and make Enter impossible to observe.
            if ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }

            // Validate as the player types, using the same rule the save layer
            // enforces, so an invalid name is caught before the write.
            let validity = save::sanitize_name(name);
            if let Err(problem) = &validity {
                ui.colored_label(theme::danger(), problem.to_string());
            } else {
                ui.label(
                    egui::RichText::new(tr!("hud.save_dialog.overwrites_any_existing_save_with"))
                        .size(12.0)
                        .color(theme::text_dim()),
                );
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("hud.save_dialog.cancel")).clicked() {
                    cancel = true;
                }
                // Enter saves, as long as the name is one the save layer will
                // accept.
                let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                let clicked = ui
                    .add_enabled(
                        validity.is_ok(),
                        egui::Button::new(tr!("hud.save_dialog.save")),
                    )
                    .clicked();
                if (clicked || enter) && validity.is_ok() {
                    submit = true;
                }
            });
        });

    if submit {
        actions.push(Action::SaveGame(name.clone()));
    }
    if cancel || submit {
        *dialog = Dialog::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(income: i64, expenses: i64) -> crate::session::TreasuryReport {
        use moc_core::Money;
        crate::session::TreasuryReport {
            balance: Money(500_000),
            income: Money(income),
            expenses: Money(expenses),
            wages: Money(income / 2),
            profits: Money(income - income / 2),
            company: Money(0),
            share_trade: moc_core::Money(0),
            dividends: moc_core::Money(0),
            by_building: vec![("Field".to_owned(), Money(income))],
            by_province: vec![("Des Moines".to_owned(), Money(income))],
            provinces_paying: 9,
        }
    }

    #[test]
    fn a_surplus_is_what_comes_in_less_what_goes_out_and_a_deficit_is_the_other_way() {
        assert_eq!(report(1_000, 400).net(), moc_core::Money(600));
        assert_eq!(report(1_000, 1_500).net(), moc_core::Money(-500));
    }

    #[test]
    fn the_treasury_breakdown_draws_for_a_surplus_a_deficit_and_an_empty_week() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            treasury_breakdown(ui, &report(24_000, 0));
            treasury_breakdown(ui, &report(1_000, 5_000));
            treasury_breakdown(
                ui,
                &crate::session::TreasuryReport {
                    by_building: Vec::new(),
                    by_province: Vec::new(),
                    provinces_paying: 0,
                    ..report(0, 0)
                },
            );
        });
    }

    #[test]
    fn the_sidebar_takes_about_a_quarter_of_a_normal_window() {
        assert_eq!(sidebar_width(1600.0), 416.0);
        assert_eq!(sidebar_width(1920.0), 480.0);
    }

    #[test]
    fn the_sidebar_stays_usable_at_the_extremes() {
        // On a small window three eighths would be too narrow to read, and on
        // an ultrawide it would swallow the map.
        assert_eq!(sidebar_width(640.0), SIDEBAR_MIN);
        assert_eq!(sidebar_width(3440.0), SIDEBAR_MAX);
        // And it never exceeds the window it sits in.
        for width in [400.0, 800.0, 1280.0, 2560.0, 5120.0] {
            assert!(
                sidebar_width(width) <= width,
                "the sidebar is wider than a {width}px window"
            );
        }
    }

    #[test]
    fn the_province_panel_has_three_tabs_and_starts_on_the_overview() {
        assert_eq!(Sidebar::default().tab, SidebarTab::Overview);
        let labels: Vec<_> = SidebarTab::ALL.iter().map(|tab| tab.label()).collect();
        assert_eq!(labels, ["Overview", "Buildings", "Stats"]);
    }

    #[test]
    fn renaming_is_tied_to_the_province_it_started_on() {
        // Selecting a different province mid-rename must not apply the typed
        // name to the new one.
        let mut sidebar = Sidebar {
            editing: Some((ProvinceId(7), "Königsberg".to_owned())),
            ..Sidebar::default()
        };

        assert!(sidebar.is_editing(ProvinceId(7)));
        assert!(!sidebar.is_editing(ProvinceId(8)));

        sidebar.cancel_edit();
        assert!(!sidebar.is_editing(ProvinceId(7)));
    }
}
