//! The Buildings tab of the province panel: a list of every kind of building, and, once one
//! is picked, a page of its own with everything to do with it: building more, and setting,
//! dividing and working what is standing.

use moc_core::Building;
use moc_core::tr;

use super::{Action, theme, widgets};
use crate::session::{GameSession, GroupRef};

/// What the Buildings tab remembers between frames: which building has its page open and how
/// many to build, and which of that building's panels are open.
#[derive(Debug, Clone, Default)]
pub struct BuildingState {
    /// The kind whose page is open, if the list is not what is showing.
    open: Option<Building>,
    /// How many of it to build.
    quantity: u32,
    /// Whether the idle ones' choice of what to make is open.
    expanded: Option<Building>,
    /// Which standing kind has its ways of working open, if any.
    modes_open: Option<Building>,
    /// Which standing kind has its groups open, if any.
    groups_open: Option<Building>,
    /// A split being set up: some of a group moving to another thing or way.
    split: Option<SplitDraft>,
    /// The share of the value of what a group makes that a new subsidy pays, in percent (25 until it is changed).
    subsidy_percent: Option<f32>,
}

impl BuildingState {
    /// The kind whose page is open, if any.
    pub fn open(&self) -> Option<Building> {
        self.open
    }

    /// Goes back to the list.
    pub fn close(&mut self) {
        self.open = None;
        self.split = None;
    }

    fn show(&mut self, building: Building) {
        self.open = Some(building);
        self.quantity = 1;
        self.split = None;
    }
}

/// The list: treasury and labour, then every kind of building, the ones standing here first.
pub fn tab(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    details: &crate::session::SelectionDetails<'_>,
) {
    // The number that decides everything else here. Labour does not travel, so this is
    // what *this state* can build with, in any of its provinces.
    let labour = details.industry.labour;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        widgets::chip(
            ui,
            &tr!(
                "buildings.tab.treasury_treasury",
                treasury = details.industry.treasury
            ),
            if details.industry.treasury.is_negative() {
                theme::danger()
            } else {
                theme::accent()
            },
        );
        if !details.industry.taxes.is_zero() {
            widgets::chip(
                ui,
                &tr!(
                    "buildings.tab.taxes_taxes_week",
                    taxes = details.industry.taxes
                ),
                theme::info(),
            );
        }
        if labour <= 0.0 {
            widgets::chip(
                ui,
                &tr!("buildings.tab.no_construction_no_capital_or"),
                theme::danger(),
            );
        } else if details.industry.sites > 0 {
            widgets::chip(
                ui,
                &tr!(
                    "buildings.tab.labour_labour_across_sites_sites",
                    labour = moc_core::i18n::number((labour) as f64, 0),
                    sites = details.industry.sites
                ),
                theme::info(),
            );
        } else {
            widgets::chip(
                ui,
                &tr!(
                    "buildings.tab.labour_labour",
                    labour = moc_core::i18n::number((labour) as f64, 0)
                ),
                theme::info(),
            );
        }
    });
    ui.add_space(6.0);

    let infos = build_infos(session, details);
    let province = details.province;
    let sections: [(&str, Vec<&BuildInfo>); 3] = [
        (
            &tr!("buildings.tab.built_here"),
            infos.iter().filter(|info| info.standing > 0).collect(),
        ),
        (
            &tr!("buildings.tab.can_build"),
            infos
                .iter()
                .filter(|info| info.standing == 0 && info.usable())
                .collect(),
        ),
        (
            &tr!("buildings.tab.no_room_here"),
            infos
                .iter()
                .filter(|info| info.standing == 0 && !info.usable())
                .collect(),
        ),
    ];
    for (title, rows) in sections {
        if rows.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        widgets::caption(ui, title);
        ui.add_space(2.0);
        for info in rows {
            if building_row(ui, session, province, info).clicked() {
                state.show(info.building);
            }
            ui.add_space(3.0);
        }
    }
    if infos.iter().all(|info| info.standing == 0) {
        ui.add_space(8.0);
        widgets::caption(ui, &tr!("buildings.tab.nothing_built_here_yet_pick"));
    }
}

/// One kind of building as a row of the list: its colour, its name, how it stands here, and
/// on the right how many there are, or what one costs.
fn building_row(
    ui: &mut egui::Ui,
    session: &GameSession,
    province: moc_map::ProvinceId,
    info: &BuildInfo,
) -> egui::Response {
    let (_, color) = widgets::category(info.building);
    let dim = !info.usable() && info.standing == 0;
    let summary = if info.standing > 0 {
        let groups = session.building_groups(province, info.building);
        let parts: Vec<String> = groups
            .iter()
            .map(|group| {
                if group.good.is_none() {
                    tr!("buildings.building_row.group_idle", group = group.count)
                } else {
                    tr!(
                        "common.count_times_name",
                        count = group.count,
                        name = group.name
                    )
                }
            })
            .collect();
        parts.join("  \u{b7}  ")
    } else if info.room == u32::MAX {
        tr!("buildings.building_row.no_limit_here")
    } else if info.room > 0 {
        tr!("buildings.building_row.room_room", room = info.room)
    } else if info.beyond > 0 {
        tr!("buildings.building_row.at_safe_limit")
    } else {
        info.note.clone()
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &info.building.name(),
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(15.0),
            color: if dim {
                theme::text_dim()
            } else {
                theme::text()
            },
            ..Default::default()
        },
    );
    job.append(
        "\n",
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(5.0),
            ..Default::default()
        },
    );
    job.append(
        &summary,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.0),
            color: theme::text_dim(),
            ..Default::default()
        },
    );
    let right = if info.standing > 0 {
        tr!("buildings.standing_times", count = info.standing)
    } else {
        info.price.to_string()
    };
    let response = ui.add(
        egui::Button::new(job)
            .right_text(
                egui::RichText::new(right)
                    .size(14.0)
                    .color(if info.standing > 0 {
                        theme::text()
                    } else {
                        theme::text_dim()
                    }),
            )
            .fill(theme::panel_raised())
            .stroke(egui::Stroke::new(1.0, theme::border()))
            .corner_radius(6.0)
            .min_size(egui::vec2(ui.available_width(), 50.0)),
    );
    // The category colour down the left edge.
    let edge = egui::Rect::from_min_max(
        response.rect.left_top() + egui::vec2(0.0, 6.0),
        response.rect.left_bottom() + egui::vec2(4.0, -6.0),
    );
    ui.painter().rect_filled(
        edge,
        egui::CornerRadius::same(2),
        color.gamma_multiply(if dim { 0.4 } else { 1.0 }),
    );
    response
}

/// The page of one building: what it is, how to put more up, and everything about the ones
/// that are standing. The back bar above it is drawn by the panel, outside the scroll.
pub fn page(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    details: &crate::session::SelectionDetails<'_>,
) {
    let infos = build_infos(session, details);
    let Some(info) = state
        .open
        .and_then(|open| infos.iter().find(|info| info.building == open))
    else {
        // Not on offer here (a different province, or not yet invented): back to the list.
        state.close();
        return;
    };
    let building = info.building;
    let (category, color) = widgets::category(building);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(building.name())
                .font(theme::display(25.0))
                .color(theme::text()),
        );
        widgets::chip(ui, &category, color);
    });
    ui.label(
        egui::RichText::new(widgets::blurb(building))
            .size(13.0)
            .color(theme::text_dim()),
    );
    ui.add_space(8.0);
    // What is standing comes first, since that is what is being run; building more is below.
    if info.standing > 0 {
        standing_card(ui, session, state, actions, details.province, info);
        ui.add_space(10.0);
    }
    build_card(ui, session, state, actions, details, info);
}

/// The bar above a building's page: back to the list, or to the province's overview.
pub fn back_bar(ui: &mut egui::Ui, state: &mut BuildingState, province_name: &str) -> BackTo {
    let mut to = BackTo::Stay;
    ui.horizontal(|ui| {
        if ui
            .add_sized(
                [110.0, 26.0],
                egui::Button::new(tr!("buildings.back_bar.buildings")),
            )
            .on_hover_text(tr!("buildings.back_bar.back_list_buildings"))
            .clicked()
        {
            state.close();
            to = BackTo::List;
        }
        if ui
            .add_sized(
                [84.0, 26.0],
                egui::Button::new(tr!("buildings.back_bar.overview")),
            )
            .on_hover_text(tr!(
                "buildings.back_bar.back_province_name",
                province_name = province_name
            ))
            .clicked()
        {
            state.close();
            to = BackTo::Overview;
        }
    });
    to
}

/// Where the back bar sent the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackTo {
    Stay,
    List,
    Overview,
}

/// What one kind of building looks like in the selected province.
struct BuildInfo {
    building: Building,
    /// How many are standing, idle ones included.
    standing: u32,
    /// Room for more at the safe figure; `u32::MAX` where nothing limits it.
    room: u32,
    /// How many more can go up past the safe figure, at a cost. Hunting only: saying "no
    /// room" for a hunting post at exactly the sustainable level would be a plain lie,
    /// since one more can always go up.
    beyond: u32,
    /// One line on why the room is what it is.
    note: String,
    /// What it has used of the pool it draws on, and how big the pool is, if it has one.
    meter: Option<(u32, u32)>,
    price: moc_core::Money,
}

impl BuildInfo {
    /// Whether any more can go up here at all.
    fn usable(&self) -> bool {
        self.room > 0 || self.beyond > 0
    }

    /// How many could be put up right now: what the ground has room for, and what the
    /// treasury can pay for.
    fn most(&self, treasury: moc_core::Money) -> u32 {
        let by_room = if self.room == u32::MAX {
            u32::MAX
        } else {
            self.room.saturating_add(self.beyond)
        };
        let by_money = if self.price.0 <= 0 {
            u32::MAX
        } else {
            u32::try_from(treasury.0.max(0) / self.price.0).unwrap_or(u32::MAX)
        };
        by_room.min(by_money)
    }
}

/// Works out what each kind of building available here looks like in this province.
fn build_infos(
    session: &GameSession,
    details: &crate::session::SelectionDetails<'_>,
) -> Vec<BuildInfo> {
    let industry = &details.industry;
    // Fields and pastures share one pool, so both show the same remaining figure, which
    // is the point of a shared pool and worth showing plainly rather than hiding.
    let land_free = industry
        .pools
        .productive_land
        .saturating_sub(industry.land_used);
    let marine_free = industry
        .pools
        .marine_space
        .saturating_sub(industry.marine_used);
    let wild_free = industry
        .pools
        .wilderness
        .saturating_sub(industry.wilderness_used);

    let mut infos = Vec::new();
    for building in Building::ALL {
        // Not merely disabled — absent. A drill in 1836 is not a thing the player cannot
        // afford, it is a thing that has not been invented, and the tech tree is where it
        // belongs until it has.
        if !industry.available.contains(&building) {
            continue;
        }
        let standing = industry
            .standing
            .iter()
            .find(|(kind, _)| *kind == building)
            .map_or(0, |(_, count)| *count);
        let beyond = match building {
            Building::HuntingPost if industry.game > 0 => {
                moc_core::IndustryLedger::capacity(building, industry.pools)
                    .saturating_sub(industry.wilderness_used)
                    .saturating_sub(wild_free)
            }
            _ => 0,
        };
        let (room, note, meter) = match building {
            Building::Field | Building::Pasture => (
                land_free,
                tr!(
                    "buildings.build_infos.land_used_productive_land_farmland",
                    land_used = industry.land_used,
                    productive_land = industry.pools.productive_land
                ),
                Some((industry.land_used, industry.pools.productive_land)),
            ),
            Building::Fishery => (
                marine_free,
                if industry.pools.marine_space == 0 {
                    tr!("buildings.build_infos.landlocked_nowhere_fish")
                } else {
                    tr!(
                        "buildings.build_infos.marine_used_marine_space_coast",
                        marine_used = industry.marine_used,
                        marine_space = industry.pools.marine_space
                    )
                },
                Some((industry.marine_used, industry.pools.marine_space)),
            ),
            // Wilderness is its own pool, and the only one that is a threshold rather than
            // a wall. The figure shown is what the land will bear; a player may build past
            // it, and the note says so plainly rather than hiding it behind a refusal.
            Building::HuntingPost => {
                let thinned = industry
                    .stocks
                    .iter()
                    .find(|(name, level)| name != "Wood" && *level < 0.6); // no-tr: a key into the stocks
                (
                    // Empty country is not huntable country. A post with nothing in range
                    // would be buildable and impossible to specialise to anything.
                    if industry.game == 0 { 0 } else { wild_free },
                    if industry.game == 0 {
                        tr!("buildings.build_infos.nothing_worth_hunting_here")
                    } else if let Some((name, level)) = thinned {
                        tr!(
                            "buildings.build_infos.wilderness_used_wilderness_sustainable_name",
                            wilderness_used = industry.wilderness_used,
                            wilderness = industry.pools.wilderness,
                            name = name,
                            level = moc_core::i18n::number((level * 100.0) as f64, 0)
                        )
                    } else if industry.over_hunting > 0 {
                        tr!(
                            "buildings.build_infos.over_hunting_posts_over_what",
                            over_hunting = industry.over_hunting
                        )
                    } else {
                        tr!(
                            "buildings.build_infos.wilderness_used_wilderness_sustainable_game",
                            wilderness_used = industry.wilderness_used,
                            wilderness = industry.pools.wilderness,
                            game = industry.game
                        )
                    },
                    Some((industry.wilderness_used, industry.pools.wilderness)),
                )
            }
            // A lumber camp lives on standing forest, which is there only where the
            // climate grows trees, and which the camps can use up.
            Building::LumberCamp => {
                let forest = industry.pools.forest;
                let left = industry
                    .stocks
                    .iter()
                    .find(|(name, _)| name == "Wood") // no-tr: a key into the stocks
                    .map(|(_, level)| *level);
                (
                    forest.saturating_sub(standing),
                    if forest == 0 {
                        tr!("buildings.build_infos.no_forest_here")
                    } else if let Some(level) = left {
                        tr!(
                            "buildings.build_infos.standing_forest_forest_used_level",
                            standing = standing,
                            forest = forest,
                            level = moc_core::i18n::number((level * 100.0) as f64, 0)
                        )
                    } else {
                        tr!(
                            "buildings.build_infos.standing_forest_forest_used",
                            standing = standing,
                            forest = forest
                        )
                    },
                    Some((standing, forest)),
                )
            }
            // Mines and quarries are limited by what is under the province: the combined
            // size of the deposits this kind of building can actually work.
            Building::SurfaceMine
            | Building::Mineshaft
            | Building::BoreWell
            | Building::OilWell
            | Building::Quarry => {
                let capacity = industry.pools.for_building(building);
                (
                    capacity.saturating_sub(standing),
                    if capacity == 0 {
                        tr!("buildings.build_infos.nothing_here_this_can_work")
                    } else {
                        tr!(
                            "buildings.build_infos.standing_capacity_deposit_slots_used",
                            standing = standing,
                            capacity = capacity
                        )
                    },
                    Some((standing, capacity)),
                )
            }
            // A port is limited by the harbour: how much coast a ship can tie up to.
            Building::Port => {
                let harbour = industry.pools.harbour;
                let standing_here = standing;
                (
                    harbour.saturating_sub(standing_here),
                    if harbour == 0 {
                        tr!("buildings.build_infos.no_harbour_here_port_needs")
                    } else {
                        let (here, whole) =
                            session.trade_here(details.province).unwrap_or_default();
                        tr!(
                            "buildings.build_infos.standing_here_harbour_berths_used",
                            standing_here = standing_here,
                            harbour = harbour,
                            here = moc_core::i18n::number((here) as f64, 1),
                            whole = moc_core::i18n::number((whole) as f64, 1)
                        )
                    },
                    Some((standing_here, harbour)),
                )
            }
            // These run on what is brought to them, not on anything the map has, so there
            // is no ceiling to show. What stops a thousandth is the price.
            Building::OilPress
            | Building::TextileMill
            | Building::SpinningMill
            | Building::FlourMill
            | Building::Bakery
            | Building::IndustrialBakery
            | Building::YeastPlant
            | Building::CultureHouse
            | Building::PublicWorks
            | Building::School
            | Building::Smelter
            | Building::DryDock
            | Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation => (
                u32::MAX,
                match building {
                    Building::PublicWorks => tr!("buildings.build_infos.adds_labour_whole_state"),
                    Building::School => tr!("buildings.build_infos.teaches_whoever_level_below"),
                    Building::Substation => {
                        let power = session.power_here(details.province);
                        tr!(
                            "buildings.build_infos.levels_levels_pass_capacity_week",
                            levels = power.levels,
                            capacity = moc_core::i18n::number((power.capacity) as f64, 0),
                            value1 = if power.links.is_empty() {
                                tr!("buildings.power_lines.nothing_yet")
                            } else {
                                power.links.join(", ")
                            }
                        )
                    }
                    Building::FossilPowerPlant
                    | Building::RenewablePowerPlant
                    | Building::NuclearPowerPlant => {
                        let power = session.power_here(details.province);
                        if power.price > 0.0 {
                            tr!(
                                "buildings.build_infos.electricity_here_price_unit_wanted",
                                price = moc_core::i18n::number((power.price) as f64, 1),
                                wanted = moc_core::i18n::number((power.wanted) as f64, 0),
                                value1 = moc_core::i18n::number((power.made) as f64, 0)
                            )
                        } else {
                            tr!("buildings.build_infos.limited_by_its_inputs_not")
                        }
                    }
                    _ => tr!("buildings.build_infos.limited_by_its_inputs_not_2"),
                },
                None,
            ),
        };
        let price = industry
            .prices
            .iter()
            .find(|(kind, _)| *kind == building)
            .map(|(_, price)| *price)
            .unwrap_or(moc_core::Money::ZERO);
        infos.push(BuildInfo {
            building,
            standing,
            room,
            beyond,
            note,
            meter,
            price,
        });
    }
    infos
}

/// The card for putting more of the building up: how much room there is, what it costs, and
/// how many.
fn build_card(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    details: &crate::session::SelectionDetails<'_>,
    info: &BuildInfo,
) {
    let province = details.province;
    let treasury = details.industry.treasury;
    let building = info.building;

    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_buttons(ui);
            widgets::caption(ui, &tr!("buildings.build_card.build_more"));
            // How much of the pool it draws on is already used.
            ui.add_space(6.0);
            if let Some((used, total)) = info.meter.filter(|(_, total)| *total > 0) {
                let fraction = used as f32 / total as f32;
                widgets::meter(ui, fraction, widgets::fill_color(fraction));
            }
            ui.label(
                egui::RichText::new(&info.note)
                    .size(12.5)
                    .color(theme::text_dim())
                    .italics(),
            );
            if info.beyond > 0 {
                ui.label(
                    egui::RichText::new(if info.room > 0 {
                        tr!(
                            "buildings.build_card.then_beyond_more_against_herd",
                            beyond = info.beyond
                        )
                    } else {
                        tr!(
                            "buildings.build_card.beyond_more_against_herd",
                            beyond = info.beyond
                        )
                    })
                    .size(12.5)
                    .color(theme::danger()),
                );
            }
            // What is already on the way: the difference between "nothing here" and
            // "three of them arriving in a month".
            if let Some(plot) = session.plot_at(province) {
                let under_way: Vec<f32> = session
                    .under_construction(plot, building)
                    .into_iter()
                    .collect();
                if !under_way.is_empty() {
                    let best = under_way.iter().cloned().fold(0.0f32, f32::max);
                    ui.label(
                        egui::RichText::new(tr!(
                            "buildings.build_card.under_way_being_built_nearest",
                            under_way = under_way.len(),
                            value1 = moc_core::i18n::number((best * 100.0) as f64, 0)
                        ))
                        .size(12.5)
                        .color(theme::accent()),
                    );
                }
            }

            ui.add_space(8.0);
            let most = info.most(treasury);
            let affordable_one = treasury.covers(info.price);
            let (word, word_color) = if info.room == u32::MAX {
                (tr!("buildings.build_card.no_limit"), theme::text_dim())
            } else if info.room > 0 {
                (
                    tr!("buildings.build_card.room_room", room = info.room),
                    theme::good(),
                )
            } else if info.beyond > 0 {
                (tr!("buildings.build_card.at_safe_limit"), theme::warn())
            } else {
                (tr!("buildings.build_card.no_room"), theme::danger())
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("buildings.build_card.price_each", price = info.price))
                        .size(14.0)
                        .color(if affordable_one {
                            theme::text()
                        } else {
                            theme::danger()
                        })
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(word).size(13.0).color(word_color));
                });
            });

            ui.add_space(6.0);
            if building == Building::Substation {
                substation_buttons(ui, session, actions, province, info, affordable_one);
                return;
            }
            // How many: a number to type or drag, and the usual ones to jump to.
            state.quantity = state.quantity.clamp(1, most.max(1));
            ui.horizontal(|ui| {
                ui.label(tr!("buildings.build_card.how_many"));
                ui.add(
                    egui::DragValue::new(&mut state.quantity)
                        .range(1..=most.max(1))
                        .speed(0.2)
                        .suffix(" \u{d7}"), // no-tr: a sign, not words
                )
                .on_hover_text(tr!("buildings.build_card.drag_or_click_type"));
                for jump in [5u32, 10] {
                    if ui
                        .add_enabled(most >= jump, raised_button(jump.to_string()))
                        .on_hover_text(tr!("buildings.build_card.build_jump", jump = jump))
                        .clicked()
                    {
                        state.quantity = jump;
                    }
                }
                if ui
                    .add_enabled(most > 1, raised_button(tr!("buildings.build_card.max")))
                    .on_hover_text(tr!("buildings.build_card.as_many_as_there_room"))
                    .clicked()
                {
                    state.quantity = most;
                }
            });
            let count = state.quantity.clamp(1, most.max(1));
            let total = info.price * count;
            let reason = if !info.usable() {
                Some(info.note.clone())
            } else if !affordable_one {
                Some(tr!(
                    "buildings.build_card.one_costs_price_treasury_has",
                    price = info.price,
                    treasury = treasury
                ))
            } else {
                None
            };
            ui.add_space(4.0);
            let build = ui.add_enabled(
                reason.is_none(),
                egui::Button::new(
                    egui::RichText::new(tr!(
                        "buildings.build_card.build_count_total",
                        count = count,
                        total = total
                    ))
                    .size(16.0)
                    .strong(),
                )
                .fill(if reason.is_none() {
                    theme::accent().gamma_multiply(0.55)
                } else {
                    theme::panel()
                })
                .min_size(egui::vec2(ui.available_width(), 36.0)),
            );
            if build.clicked() {
                actions.push(Action::Build(province, building, count));
            }
            if let Some(reason) = reason {
                ui.label(
                    egui::RichText::new(reason)
                        .size(12.5)
                        .color(theme::danger()),
                );
            }
        });
}

/// Makes the buttons inside a raised card stand out from it: darker, with an edge, so a
/// plain button is never the same colour as the card behind it.
fn card_buttons(ui: &mut egui::Ui) {
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.weak_bg_fill = theme::panel();
    widgets.inactive.bg_stroke = egui::Stroke::new(1.0, theme::border());
}

/// A small button that stands out from the raised card it sits on.
fn raised_button(label: String) -> egui::Button<'static> {
    egui::Button::new(label)
        .small()
        .fill(theme::panel())
        .stroke(egui::Stroke::new(1.0, theme::border()))
}

/// A substation is built toward a neighbour, so it has its own pair of buttons.
fn substation_buttons(
    ui: &mut egui::Ui,
    session: &GameSession,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    info: &BuildInfo,
    affordable: bool,
) {
    let buildable = info.usable() && affordable;
    // The click on the map says which neighbour.
    if session.placing_substation == Some(province) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!(
                    "buildings.substation_buttons.click_neighbouring_province_map"
                ))
                .size(13.0)
                .color(theme::accent()),
            );
            if ui
                .button(tr!("buildings.substation_buttons.cancel"))
                .clicked()
            {
                actions.push(Action::CancelPlacing);
            }
        });
        return;
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                buildable,
                egui::Button::new(tr!("buildings.substation_buttons.wire_neighbour")),
            )
            .on_hover_text(tr!(
                "buildings.substation_buttons.choose_neighbouring_province_wire_it"
            ))
            .clicked()
        {
            actions.push(Action::PlaceSubstation(province));
        }
        // Capacity on a line that is already there needs no new direction.
        if !session.power_neighbours(province).is_empty()
            && ui
                .add_enabled(
                    buildable,
                    egui::Button::new(tr!("buildings.substation_buttons.add_level")),
                )
                .on_hover_text(tr!(
                    "buildings.substation_buttons.another_level_lines_already_here"
                ))
                .clicked()
        {
            actions.push(Action::Build(province, Building::Substation, 1));
        }
    });
    if !affordable {
        ui.label(
            egui::RichText::new(tr!(
                "buildings.substation_buttons.one_costs_price",
                price = info.price
            ))
            .size(12.5)
            .color(theme::danger()),
        );
    }
}

/// The buildings of this kind that are standing: what they are set to, and the controls for
/// that.
fn standing_card(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    info: &BuildInfo,
) {
    let building = info.building;
    let (_, color) = widgets::category(building);
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_buttons(ui);
            ui.horizontal(|ui| {
                widgets::caption(ui, &tr!("buildings.standing_card.standing_here"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(tr!("buildings.standing_times", count = info.standing))
                            .size(16.0)
                            .color(theme::text())
                            .strong(),
                    );
                });
            });

            // How they stand divided among what they make: three presses on olive oil, two
            // on sunflower, one not set to anything yet.
            let groups = session.building_groups(province, building);
            for group in &groups {
                ui.horizontal(|ui| {
                    if group.good.is_none() {
                        widgets::dot(ui, theme::text_dim());
                        ui.label(
                            egui::RichText::new(tr!(
                                "buildings.standing_card.group_idle",
                                group = group.count
                            ))
                            .size(13.0)
                            .color(theme::text_dim()),
                        );
                        widgets::caption(ui, &tr!("buildings.standing_card.not_set_anything_yet"));
                    } else {
                        widgets::dot(ui, color);
                        ui.label(
                            egui::RichText::new(tr!(
                                "common.count_times_name",
                                count = group.count,
                                name = group.name
                            ))
                            .size(13.0),
                        );
                        if !group.ways.is_empty() {
                            widgets::chip(ui, &group.ways, theme::info());
                        }
                    }
                });
            }
            let idle = if building == Building::Substation {
                0
            } else {
                session.idle_count(province, building)
            };
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // A building that has gone up and been set to nothing is a shed: the market
                // skips it entirely. This is the control that makes it a wheat field.
                if idle > 0
                    && ui
                        .add(raised_button(tr!(
                            "buildings.standing_card.set_idle_idle",
                            idle = idle
                        )))
                        .on_hover_text(tr!("buildings.standing_card.choose_what_idle_ones_make"))
                        .clicked()
                {
                    state.expanded = (state.expanded != Some(building)).then_some(building);
                }
                // Splitting what they make between several things, and putting it back
                // together.
                if building != Building::Substation
                    && !groups.is_empty()
                    && ui
                        .add(raised_button(tr!("buildings.standing_card.groups")))
                        .on_hover_text(tr!(
                            "buildings.standing_card.split_these_buildings_between_things"
                        ))
                        .clicked()
                {
                    state.groups_open = (state.groups_open != Some(building)).then_some(building);
                    state.split = None;
                }
                // How the buildings are worked, for the kinds that have more than one way.
                if !session.mode_groups(province, building).is_empty()
                    && ui
                        .add(raised_button(tr!("buildings.standing_card.ways_working")))
                        .on_hover_text(tr!("buildings.standing_card.how_all_these_buildings_are"))
                        .clicked()
                {
                    state.modes_open = (state.modes_open != Some(building)).then_some(building);
                }
            });

            if idle > 0 && state.expanded == Some(building) {
                ui.add_space(4.0);
                set_list(ui, session, actions, province, building, idle);
            }
            if state.groups_open == Some(building) {
                ui.add_space(4.0);
                groups_panel(ui, session, state, actions, province, building);
            }
            if state.modes_open == Some(building) {
                ui.add_space(4.0);
                modes_list(ui, session, actions, province, building);
            }
            if building == Building::Substation {
                substation_lines(ui, session, actions, province);
            }
        });
}

/// What the idle buildings of a kind could be set to here.
fn set_list(
    ui: &mut egui::Ui,
    session: &GameSession,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
    idle: u32,
) {
    let options = session.options_for(province, building);
    if options.is_empty() {
        widgets::caption(ui, &tr!("buildings.set_list.nothing_this_ground_will_give"));
        return;
    }
    widgets::caption(ui, tr!("buildings.set_list.set_all_idle_idle", idle = idle));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (key, name) in options {
            if ui
                .add(raised_button(name.clone()))
                .on_hover_text(tr!(
                    "buildings.set_list.set_idle_idle_ones_name",
                    idle = idle,
                    name = name
                ))
                .clicked()
            {
                actions.push(Action::Specialise(province, building, key, idle));
            }
        }
    });
}

/// How the buildings of a kind are worked, a choice at a time.
fn modes_list(
    ui: &mut egui::Ui,
    session: &GameSession,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
) {
    for group in session.mode_groups(province, building) {
        let base = if group.axis.is_empty() {
            tr!(
                "common.count_times_name",
                count = group.count,
                name = group.good_name
            )
        } else {
            tr!(
                "common.count_times_name_detail",
                count = group.count,
                name = group.good_name,
                detail = group.axis
            )
        };
        ui.label(egui::RichText::new(base).size(13.0).strong());
        if group.mixed {
            widgets::caption(
                ui,
                &tr!("buildings.modes_list.worked_differently_pick_one_make"),
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for option in &group.options {
                let response = ui.add_enabled(
                    option.needs.is_none(),
                    egui::Button::selectable(option.current, option.name.clone()).small(),
                );
                let hover = match &option.needs {
                    Some(tech) => {
                        tr!(
                            "buildings.modes_list.description_summary_needs_tech",
                            description = option.description,
                            summary = option.summary,
                            tech = tech
                        )
                    }
                    None => format!("{}\n{}", option.description, option.summary),
                };
                if response
                    .on_hover_text(hover.clone())
                    .on_disabled_hover_text(hover)
                    .clicked()
                    && !option.current
                {
                    actions.push(Action::SetMode(
                        province,
                        building,
                        group.good.clone(),
                        option.key.clone(),
                    ));
                }
            }
        });
        ui.add_space(4.0);
    }
}

/// The lines out of a province, each of which can be taken out or pointed somewhere else.
fn substation_lines(
    ui: &mut egui::Ui,
    session: &GameSession,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
) {
    let redirecting = session.redirecting_link;
    for other in session.power_neighbours(province) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr!(
                    "buildings.substation_lines.wired_unwrap_or",
                    value1 = session.province_name(other).unwrap_or("?")
                ))
                .size(13.0),
            );
            if redirecting == Some((province, other)) {
                ui.label(
                    egui::RichText::new(tr!("buildings.substation_lines.click_province"))
                        .size(12.0)
                        .color(theme::accent()),
                );
                if ui
                    .small_button(tr!("buildings.substation_lines.cancel"))
                    .clicked()
                {
                    actions.push(Action::CancelPlacing);
                }
            } else {
                if ui
                    .small_button(tr!("buildings.substation_lines.redirect"))
                    .on_hover_text(tr!(
                        "buildings.substation_lines.run_this_line_another_neighbouring"
                    ))
                    .clicked()
                {
                    actions.push(Action::RedirectLink(province, other));
                }
                if ui
                    .small_button(tr!("buildings.substation_lines.remove"))
                    .on_hover_text(tr!("buildings.substation_lines.take_this_line_out_grid"))
                    .clicked()
                {
                    actions.push(Action::RemoveLink(province, other));
                }
            }
        });
    }
}

/// The groups one kind of building is divided into, with what can be done to each: take one
/// out or put one in, split some of it off to another thing or another way of working, or
/// merge it into another group.
///
/// A group is the buildings set to one thing *and* worked one way, so three logging camps on
/// coal and one on oil are two groups of wood, and the second is made by splitting one camp
/// off to the same thing with another tool.
fn groups_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
) {
    let groups = session.building_groups(province, building);
    let options = session.options_for(province, building);
    let idle = groups
        .iter()
        .find(|group| group.good.is_none())
        .map_or(0, |group| group.count);
    let label_of = |group: &crate::session::BuildingGroup| {
        if group.ways.is_empty() {
            tr!(
                "common.count_times_name",
                count = group.count,
                name = group.name
            )
        } else {
            tr!(
                "common.count_times_name_detail",
                count = group.count,
                name = group.name,
                detail = group.ways
            )
        }
    };
    let mut close_split = false;
    // The page scrolls; a second scroll area inside it would only clip the split editor.
    ui.scope(|ui| {
        for group in &groups {
            let here = group.at();
            // One card to a group, its controls stacked a row to each, so nothing runs off the panel.
            egui::Frame::new()
                .fill(theme::panel_sunken())
                .stroke(egui::Stroke::new(1.0, theme::border()))
                .corner_radius(egui::CornerRadius::same(theme::rounding()))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.label(
                        egui::RichText::new(label_of(group))
                            .font(theme::strong(14.0))
                            .color(theme::text()),
                    );
                    if group.good.is_some() {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(tr!("buildings.groups_panel.this_group"))
                                    .size(12.5)
                                    .color(theme::text_dim()),
                            );
                            if ui
                                .add(egui::Button::new("\u{2212}").min_size(egui::vec2(28.0, 24.0)))
                                .on_hover_text(tr!("buildings.groups_panel.take_one_out_this_group"))
                                .clicked()
                            {
                                actions.push(Action::MoveBuildings(
                                    province,
                                    building,
                                    here.clone(),
                                    GroupRef::default(),
                                    1,
                                ));
                            }
                            if ui
                                .add_enabled(
                                    idle > 0,
                                    egui::Button::new("+").min_size(egui::vec2(28.0, 24.0)),
                                )
                                .on_hover_text(tr!("buildings.groups_panel.put_one_idle_building_into"))
                                .clicked()
                            {
                                actions.push(Action::MoveBuildings(
                                    province,
                                    building,
                                    GroupRef::default(),
                                    here.clone(),
                                    1,
                                ));
                            }
                        });
                    }
                    if group.good.is_some() && session.state.player.is_some() {
                        subsidy_controls(ui, session, state, actions, province, building, group);
                    }
                    ui.horizontal_wrapped(|ui| {
                        let splitting = state
                            .split
                            .as_ref()
                            .is_some_and(|draft| draft.building == building && draft.from == here);
                        let label = if splitting { tr!("buildings.groups_panel.cancel") } else { tr!("buildings.groups_panel.split") };
                        if ui
                            .add(raised_button(label.to_owned()))
                            .on_hover_text(
                                tr!("buildings.groups_panel.move_some_these_something_else"),
                            )
                            .clicked()
                        {
                            state.split = (!splitting).then(|| SplitDraft {
                                building,
                                from: here.clone(),
                                count: 1,
                                to: group.good.clone(),
                                ways: here
                                    .modes
                                    .split(',')
                                    .filter(|key| !key.is_empty())
                                    .map(str::to_owned)
                                    .collect(),
                            });
                        }
                        let others: Vec<_> = groups
                            .iter()
                            .filter(|other| other.good.is_some() && other.at() != here)
                            .collect();
                        if group.good.is_some() && !others.is_empty() {
                            egui::ComboBox::from_id_salt((
                                "merge",
                                building.key(),
                                &here.good,
                                &here.modes,
                            ))
                            .selected_text(tr!("buildings.groups_panel.merge_into"))
                            .show_ui(ui, |ui| {
                                for other in others {
                                    if ui
                                        .selectable_label(false, label_of(other))
                                        .on_hover_text(
                                            tr!("buildings.groups_panel.move_every_building_this_group"),
                                        )
                                        .clicked()
                                    {
                                        actions.push(Action::MoveBuildings(
                                            province,
                                            building,
                                            here.clone(),
                                            other.at(),
                                            group.count,
                                        ));
                                    }
                                }
                            });
                        }
                    });
                    // The split being set up for this group: how many, to what, and how worked.
                    if let Some(draft) = state
                        .split
                        .as_mut()
                        .filter(|draft| draft.building == building && draft.from == here)
                    {
                        draft.count = draft.count.clamp(1, group.count);
                        // Stacked, a line to each choice, so nothing runs off the panel.
                        egui::Frame::new()
                            .fill(theme::panel())
                            .stroke(egui::Stroke::new(1.0, theme::border()))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(tr!("buildings.groups_panel.move"));
                                    ui.add(
                                        egui::DragValue::new(&mut draft.count)
                                            .range(1..=group.count),
                                    );
                                    ui.label("to");
                                    let chosen = match &draft.to {
                                        Some(key) => options
                                            .iter()
                                            .find(|(candidate, _)| candidate == key)
                                            .map_or_else(|| key.clone(), |(_, name)| name.clone()),
                                        None => tr!("buildings.groups_panel.idle"),
                                    };
                                    let before = draft.to.clone();
                                    egui::ComboBox::from_id_salt(("split to", building.key()))
                                        .selected_text(chosen)
                                        .show_ui(ui, |ui| {
                                            if group.good.is_some() {
                                                ui.selectable_value(&mut draft.to, None, tr!("buildings.groups_panel.idle_2"));
                                            }
                                            for (key, name) in &options {
                                                ui.selectable_value(
                                                    &mut draft.to,
                                                    Some(key.clone()),
                                                    name,
                                                );
                                            }
                                        });
                                    // A different thing starts worked the plain way.
                                    if draft.to != before {
                                        draft.ways.clear();
                                    }
                                });
                                // How they are worked there: one choice for each way the building has.
                                if let Some(good) = draft.to.clone() {
                                    for axis in session.ways_for(province, building, &good) {
                                        if axis.options.len() < 2 {
                                            continue;
                                        }
                                        let keys: Vec<&str> =
                                            axis.options.iter().map(|o| o.key.as_str()).collect();
                                        let in_use = axis
                                            .options
                                            .iter()
                                            .find(|option| draft.ways.contains(&option.key))
                                            .unwrap_or(&axis.options[0]);
                                        ui.horizontal(|ui| {
                                            ui.label(if axis.axis.is_empty() {
                                                tr!("buildings.groups_panel.worked_by")
                                            } else {
                                                axis.axis.clone()
                                            });
                                            egui::ComboBox::from_id_salt((
                                                "split ways", // no-tr: a sign, not words
                                                building.key(),
                                                &axis.axis,
                                            ))
                                            .selected_text(in_use.name.clone())
                                            .show_ui(
                                                ui,
                                                |ui| {
                                                    for (index, option) in
                                                        axis.options.iter().enumerate()
                                                    {
                                                        let picked = option.key == in_use.key;
                                                        let hover = match &option.needs {
                                                            Some(tech) => tr!("buildings.groups_panel.description_summary_needs_tech", description = option.description, summary = option.summary, tech = tech),
                                                            None => {
                                                                format!(
                                                                    "{}\n{}",
                                                                    option.description,
                                                                    option.summary
                                                                )
                                                            }
                                                        };
                                                        let response = ui
                                                            .add_enabled(
                                                                option.needs.is_none(),
                                                                egui::Button::selectable(
                                                                    picked,
                                                                    option.name.clone(),
                                                                ),
                                                            )
                                                            .on_hover_text(hover)
                                                            .on_disabled_hover_text(tr!("buildings.groups_panel.needs_unwrap_or_default", value1 = option
                                                                    .needs
                                                                    .clone()
                                                                    .unwrap_or_default()));
                                                        if response.clicked() {
                                                            draft.ways.retain(|key| {
                                                                !keys.contains(&key.as_str())
                                                            });
                                                            if index > 0 {
                                                                draft.ways.push(option.key.clone());
                                                            }
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                    }
                                }
                                // Moving a group to exactly where it already is, or idle ones to
                                // idle, is nothing at all.
                                let target = draft.target();
                                let ready =
                                    target != here && !(group.good.is_none() && draft.to.is_none());
                                if ui
                                    .add_enabled(
                                        ready,
                                        egui::Button::new(tr!("buildings.groups_panel.move_2"))
                                            .min_size(egui::vec2(ui.available_width(), 28.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::MoveBuildings(
                                        province,
                                        building,
                                        here.clone(),
                                        target,
                                        draft.count,
                                    ));
                                    close_split = true;
                                }
                            });
                    }
                });
            ui.add_space(6.0);
        }
    });
    if close_split {
        state.split = None;
    }
}

/// What the government pays toward a group: how many of its buildings are covered, one more or one fewer, and the rate.
fn subsidy_controls(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
    group: &crate::session::BuildingGroup,
) {
    let here = group.at();
    let (covered, rate) = session
        .subsidy_on(province, building, &here)
        .unwrap_or((0, 0.0));
    let percent = state.subsidy_percent.get_or_insert(25.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(tr!("buildings.subsidy_controls.subsidy"))
                .size(12.5)
                .color(theme::text_dim()),
        );
        ui.label(
            egui::RichText::new(if covered == 0 {
                tr!("buildings.subsidy_controls.none")
            } else {
                tr!(
                    "buildings.subsidy_controls.covered_group_paid_rate",
                    covered = covered,
                    group = group.count,
                    rate = moc_core::i18n::number((rate * 100.0) as f64, 0)
                )
            })
            .font(theme::strong(13.0))
            .color(if covered == 0 {
                theme::text_dim()
            } else {
                theme::good()
            }),
        );
        if ui
            .add_enabled(
                covered > 0,
                egui::Button::new("\u{2212}$").min_size(egui::vec2(34.0, 24.0)),
            )
            .on_hover_text(tr!(
                "buildings.subsidy_controls.subsidise_one_building_fewer_this"
            ))
            .clicked()
        {
            actions.push(Action::SetSubsidy(
                province,
                building,
                here.clone(),
                covered - 1,
                rate,
            ));
        }
        if ui
            .add_enabled(
                covered < group.count,
                egui::Button::new("+$").min_size(egui::vec2(34.0, 24.0)),
            )
            .on_hover_text(tr!(
                "buildings.subsidy_controls.have_treasury_pay_share_value"
            ))
            .clicked()
        {
            let rate = if covered > 0 { rate } else { *percent / 100.0 };
            actions.push(Action::SetSubsidy(
                province,
                building,
                here.clone(),
                covered + 1,
                rate,
            ));
        }
        ui.add(
            egui::DragValue::new(percent)
                .range(1.0..=100.0)
                .suffix("%")
                .speed(0.5),
        )
        .on_hover_text(tr!("buildings.subsidy_controls.share_value_what_they_make"));
        if covered > 0
            && ui
                .add(raised_button(tr!("buildings.subsidy_controls.set_rate")))
                .on_hover_text(tr!(
                    "buildings.subsidy_controls.change_rate_those_already_subsidised"
                ))
                .clicked()
        {
            actions.push(Action::SetSubsidy(
                province,
                building,
                here,
                covered,
                *percent / 100.0,
            ));
        }
    });
}

/// Part of a group of buildings on its way to being set to something else, or worked another
/// way: how many, and where they go.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SplitDraft {
    building: Building,
    /// The group they come out of.
    from: GroupRef,
    /// How many.
    count: u32,
    /// The good key of what they go to, or `None` for idle.
    to: Option<String>,
    /// The ways of working they go to, as mode keys. The plain way of a choice is not here.
    ways: Vec<String>,
}

impl SplitDraft {
    /// The group the buildings would join as things stand.
    fn target(&self) -> GroupRef {
        GroupRef {
            good: self.to.clone(),
            modes: if self.to.is_some() {
                moc_core::industry::normalize_modes(&self.ways.join(","))
            } else {
                String::new()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_building_page_opens_with_one_to_build_and_closes_back_to_the_list() {
        let mut state = BuildingState {
            quantity: 7,
            ..BuildingState::default()
        };
        assert_eq!(state.open(), None);
        state.show(Building::LumberCamp);
        assert_eq!(state.open(), Some(Building::LumberCamp));
        assert_eq!(state.quantity, 1, "a fresh page starts at one");
        state.close();
        assert_eq!(state.open(), None);
    }
}
