//! The Buildings tab of the province panel: a list of every building, and, once one is picked,
//! a page of its own with everything to do with it: building more of a building subtype, and
//! switching, dividing and working what is standing. A mine or a bakery is one row and one
//! page, though underneath each is two kinds (`moc_core::Family`).

use moc_core::construction::Allotment;
use moc_core::tr;
use moc_core::{Building, Family};

use super::{Action, theme, widgets};
use crate::session::{GameSession, GroupRef, Material, SubtypeOffer, SwitchTo};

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
    /// The building subtype picked to build.
    subtype: Option<(Building, String)>,
    /// The form of a mine or a bakery picked to build, where the player has picked one.
    form: Option<Building>,
    /// What the player means to offer a company for each building, where they have changed it.
    offers: std::collections::BTreeMap<(Option<moc_core::GoodId>, moc_core::CompanyId), i64>,
}

impl BuildingState {
    /// Opens a building's page, for drawing it in a test.
    #[cfg(test)]
    pub fn open_page(&mut self, building: Building) {
        self.show(building);
    }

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
        self.subtype = None;
        self.form = None;
        self.offers.clear();
    }
}

/// The list: treasury and labour, then every kind of building, the ones standing here first.
pub fn tab(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    details: &crate::session::SelectionDetails<'_>,
    actions: &mut Vec<Action>,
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
    companies_here(ui, session, details, actions);
    super::exchanges::province_card(ui, session, details.province);
    ui.add_space(6.0);

    let infos = build_infos(session, details);
    let province = details.province;
    let rows: Vec<Row> = rows(&infos)
        .into_iter()
        .map(|members| {
            let under_way = session.works(province, &buildings_of(&members)).len();
            Row { members, under_way }
        })
        .collect();
    let sections: [(&str, Vec<&Row>); 3] = [
        (
            &tr!("buildings.tab.built_here"),
            rows.iter().filter(|row| row.built()).collect(),
        ),
        (
            &tr!("buildings.tab.can_build"),
            rows.iter()
                .filter(|row| !row.built() && row.usable())
                .collect(),
        ),
        (
            &tr!("buildings.tab.no_room_here"),
            rows.iter()
                .filter(|row| !row.built() && !row.usable())
                .collect(),
        ),
    ];
    for (title, listed) in sections {
        if listed.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        widgets::caption(ui, title);
        ui.add_space(2.0);
        for row in listed {
            if building_row(ui, session, province, row).clicked() {
                state.show(row.members[0].building);
            }
            ui.add_space(3.0);
        }
    }
    if rows.iter().all(|row| !row.built()) {
        ui.add_space(8.0);
        widgets::caption(ui, &tr!("buildings.tab.nothing_built_here_yet_pick"));
    }
}

/// Whether two kinds are one building to the player.
fn one_building(a: Building, b: Building) -> bool {
    a.can_become(b)
}

/// The kinds on offer, gathered into the buildings the player sees.
fn rows(infos: &[BuildInfo]) -> Vec<Vec<&BuildInfo>> {
    let mut rows: Vec<Vec<&BuildInfo>> = Vec::new();
    for info in infos {
        match rows
            .iter_mut()
            .find(|row| one_building(row[0].building, info.building))
        {
            Some(row) => row.push(info),
            None => rows.push(vec![info]),
        }
    }
    rows
}

fn buildings_of(members: &[&BuildInfo]) -> Vec<Building> {
    members.iter().map(|info| info.building).collect()
}

/// The name of the building a kind belongs to.
fn title(building: Building) -> String {
    building
        .family()
        .map_or_else(|| building.name(), Family::name)
}

/// One building of the list.
struct Row<'a> {
    members: Vec<&'a BuildInfo>,
    /// How many building works are going on for it here.
    under_way: usize,
}

impl Row<'_> {
    fn standing(&self) -> u32 {
        self.members.iter().map(|info| info.standing).sum()
    }

    fn built(&self) -> bool {
        self.standing() > 0 || self.under_way > 0
    }

    fn usable(&self) -> bool {
        self.members.iter().any(|info| info.usable())
    }
}

/// One building as a row of the list: its colour, its name, how it stands here, and on the
/// right how many there are, or what the cheapest costs.
fn building_row(
    ui: &mut egui::Ui,
    session: &GameSession,
    province: moc_map::ProvinceId,
    row: &Row<'_>,
) -> egui::Response {
    let first = row.members[0];
    let (_, color) = widgets::category(first.building);
    let dim = !row.usable() && !row.built();
    let standing = row.standing();
    let summary = if row.built() {
        // What they make, with the two forms of a building counted together.
        let mut made: Vec<(String, u32)> = Vec::new();
        let mut idle = 0;
        for info in &row.members {
            for group in session.building_groups(province, info.building) {
                if group.good.is_none() {
                    idle += group.count;
                    continue;
                }
                match made.iter_mut().find(|(name, _)| *name == group.name) {
                    Some((_, count)) => *count += group.count,
                    None => made.push((group.name, group.count)),
                }
            }
        }
        let mut parts: Vec<String> = made
            .iter()
            .map(|(name, count)| tr!("common.count_times_name", count = *count, name = name))
            .collect();
        if idle > 0 {
            parts.push(tr!("buildings.building_row.group_idle", group = idle));
        }
        if row.under_way > 0 {
            parts.push(tr!(
                "buildings.building_row.under_way",
                count = row.under_way
            ));
        }
        parts.join("  \u{b7}  ")
    } else if first.building == Building::Canal {
        tr!("buildings.building_row.canal_way")
    } else if row.members.iter().any(|info| info.room == u32::MAX) {
        tr!("buildings.building_row.no_limit_here")
    } else if let Some(info) = row.members.iter().find(|info| info.room > 0) {
        tr!("buildings.building_row.room_room", room = info.room)
    } else if row.members.iter().any(|info| info.beyond > 0) {
        tr!("buildings.building_row.at_safe_limit")
    } else {
        first.note.clone()
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &title(first.building),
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
    let right = if standing > 0 {
        tr!("buildings.standing_times", count = standing)
    } else if first.building == Building::Canal {
        // A canal is priced by the province it crosses, not by the building.
        tr!(
            "buildings.building_row.canal_price",
            price = moc_core::Money(moc_core::dug::PRICE_PER_PROVINCE)
        )
    } else {
        // The cheapest of what could be built of it.
        let offers = session.subtype_offers(province, &buildings_of(&row.members), None);
        match (
            offers.iter().map(|offer| offer.price).min(),
            offers.iter().map(|offer| offer.price).max(),
        ) {
            (Some(low), Some(high)) if low != high => {
                tr!("buildings.building_row.from_price", price = low)
            }
            (Some(low), _) => low.to_string(),
            _ => first.price.to_string(),
        }
    };
    let response = ui.add(
        egui::Button::new(job)
            .right_text(
                egui::RichText::new(right)
                    .size(14.0)
                    .color(if standing > 0 {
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
    let members: Vec<&BuildInfo> = infos
        .iter()
        .filter(|info| {
            state
                .open
                .is_some_and(|open| one_building(open, info.building))
        })
        .collect();
    let Some(&first) = members.first() else {
        // Not on offer here (a different province, or not yet invented): back to the list.
        state.close();
        return;
    };
    let building = first.building;
    let (category, color) = widgets::category(building);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title(building))
                .font(theme::display(25.0))
                .color(theme::text()),
        );
        widgets::chip(ui, &category, color);
    });
    ui.label(
        egui::RichText::new(match building.family() {
            Some(Family::Mine) => tr!("widgets.blurb.digs_what_lies_under_province"),
            Some(Family::Bakery) => tr!("widgets.blurb.bakes_bread_small_or_great"),
            Some(Family::Creamery) => tr!("widgets.blurb.makes_butter_and_cheese"),
            None => widgets::blurb(building),
        })
        .size(13.0)
        .color(theme::text_dim()),
    );
    ui.add_space(8.0);
    // What is standing comes first, since that is what is being run; building more is below.
    for info in members.iter().filter(|info| info.standing > 0) {
        standing_card(ui, session, state, actions, details.province, info);
        ui.add_space(10.0);
    }
    // Depots open and close on their own, so there is nothing here to order.
    if building == Building::FreightDepot {
        widgets::caption(ui, &depot_note(session));
        return;
    }
    // A canal is not ordered by the number: its way is picked on the map.
    if building == Building::Canal {
        super::canal_dig::province_card(ui, session, details.province, actions);
        return;
    }
    works_card(ui, session, details.province, &buildings_of(&members));
    build_card(ui, session, state, actions, details, &members);
}

/// How much of the country's hauling its depots did last week.
fn depot_note(session: &GameSession) -> String {
    tr!(
        "buildings.depot_note",
        share = moc_core::i18n::percent(f64::from(session.freight_served()) * 100.0, 0)
    )
}

/// The building work going on for a building here: what is going up, and what is being switched.
fn works_card(
    ui: &mut egui::Ui,
    session: &GameSession,
    province: moc_map::ProvinceId,
    buildings: &[Building],
) {
    let works = session.works(province, buildings);
    if works.is_empty() {
        return;
    }
    let what = |building: Building, name: &Option<String>| match name {
        Some(name) => tr!(
            "buildings.works.subtype",
            name = name,
            building = building.name()
        ),
        None => building.name(),
    };
    // Alike pieces of work are one line, showing the one furthest along.
    let mut lines: Vec<(String, u32, f32)> = Vec::new();
    let mut waiting: Vec<&str> = works
        .iter()
        .filter_map(|work| work.waiting.as_deref())
        .collect();
    waiting.sort_unstable();
    waiting.dedup();
    for work in &works {
        let to = what(work.building, &work.name);
        if let Some(method) = &work.installing {
            let text = tr!("buildings.works.installing", method = method, what = to);
            match lines.iter_mut().find(|(line, ..)| *line == text) {
                Some((_, count, best)) => {
                    *count += 1;
                    *best = best.max(work.progress);
                }
                None => lines.push((text, 1, work.progress)),
            }
            continue;
        }
        let text = match &work.switching {
            Some((building, name)) => {
                let from = match name {
                    Some(_) => what(*building, name),
                    None => tr!("buildings.works.idle", building = building.name()),
                };
                tr!("buildings.works.switching", from = from, to = to)
            }
            None => tr!("buildings.works.new", what = to),
        };
        match lines.iter_mut().find(|(line, ..)| *line == text) {
            Some((_, count, best)) => {
                *count += 1;
                *best = best.max(work.progress);
            }
            None => lines.push((text, 1, work.progress)),
        }
    }
    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::caption(ui, &tr!("buildings.works.caption"));
            for (text, count, progress) in lines {
                ui.label(
                    egui::RichText::new(tr!(
                        "buildings.works.line",
                        count = count,
                        what = text,
                        percent = moc_core::i18n::number(f64::from(progress * 100.0), 0)
                    ))
                    .size(13.0),
                );
                widgets::meter(ui, progress, theme::accent());
            }
            for good in &waiting {
                ui.label(
                    egui::RichText::new(tr!("buildings.works.waiting_for", good = good))
                        .size(12.5)
                        .color(theme::warn()),
                );
            }
        });
    ui.add_space(10.0);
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
    /// Whether this is the first works of a state with nothing to build with, raised by its homesteaders.
    homestead: bool,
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
        // Freight depots are listed where they stand; they cannot be put up by hand. Canals are listed where
        // they stand or run, and where one could be dug from.
        if matches!(building, Building::FreightDepot | Building::Canal)
            && !industry
                .standing
                .iter()
                .any(|&(kind, count)| kind == building && count > 0)
            && !(building == Building::Canal
                && (session.can_dig_from(details.province)
                    || !session.digs_at(details.province).is_empty()))
        {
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
            // Hives share nothing: there is room for one for each stretch of wild or farm land.
            Building::Apiary => {
                let room = industry
                    .pools
                    .wilderness
                    .saturating_add(industry.pools.productive_land);
                (
                    room.saturating_sub(standing),
                    tr!("buildings.build_infos.hives_take_no_ground"),
                    Some((standing, room)),
                )
            }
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
            // size of the deposits this kind of building can actually work. The two forms of
            // the Mine share one set of seams.
            Building::SurfaceMine
            | Building::Mineshaft
            | Building::BoreWell
            | Building::OilWell
            | Building::Quarry => {
                let (standing, capacity) = if building.family() == Some(Family::Mine) {
                    session.mine_slots(details.province)
                } else {
                    (standing, industry.pools.for_building(building))
                };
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
            | Building::FoodWorks
            | Building::Cannery
            | Building::Creamery
            | Building::FactoryCreamery
            | Building::CandleMaker
            | Building::Refinery
            | Building::Bakery
            | Building::IndustrialBakery
            | Building::LeavenWorks
            | Building::Sawmill
            | Building::IndustrialMill
            | Building::Kiln
            | Building::PartsWorks
            | Building::VehiclePlant
            | Building::Housing
            | Building::PublicWorks
            | Building::School
            | Building::Smelter
            | Building::DryDock
            | Building::FreightDepot
            | Building::FossilPowerPlant
            | Building::RenewablePowerPlant
            | Building::NuclearPowerPlant
            | Building::Substation
            | Building::Pipeline
            | Building::Canal => (
                u32::MAX,
                match building {
                    Building::Canal => tr!("buildings.build_infos.canals_stand"),
                    Building::Pipeline => tr!("buildings.build_infos.pipeline_sections"),
                    Building::PublicWorks => tr!("buildings.build_infos.adds_labour_whole_state"),
                    Building::Housing => {
                        let (needed, homes, price) = session.housing_here(details.province);
                        // Before the first week nothing has been counted.
                        if needed <= 0.0 && homes <= 0.0 {
                            tr!("buildings.build_infos.housing_uncounted")
                        } else {
                            tr!(
                                "buildings.build_infos.housing_here",
                                needed = moc_core::i18n::number(f64::from(needed), 2),
                                homes = moc_core::i18n::number(f64::from(homes), 2),
                                price = moc_core::i18n::number(f64::from(price), 1)
                            )
                        }
                    }
                    Building::School => tr!("buildings.build_infos.teaches_whoever_level_below"),
                    Building::FreightDepot => depot_note(session),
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
        let homestead =
            building == Building::PublicWorks && session.homestead_works(details.province);
        let (price, note, room) = if homestead {
            (
                price * moc_core::construction::HOMESTEAD_PRICE as u32,
                tr!("buildings.build_infos.homesteaders_raise_first"),
                1,
            )
        } else {
            (price, note, room)
        };
        infos.push(BuildInfo {
            building,
            standing,
            room,
            beyond,
            note,
            meter,
            price,
            homestead,
        });
    }
    infos
}

/// The card for putting more of the building up: which building subtype, how much room there
/// is, what it costs, and how many.
fn build_card(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    details: &crate::session::SelectionDetails<'_>,
    members: &[&BuildInfo],
) {
    let province = details.province;
    let treasury = details.industry.treasury;
    let family = members[0].building.family();
    // A bakery or creamery's forms are its building subtypes, with what it makes picked after.
    let bakery = matches!(family, Some(Family::Bakery | Family::Creamery));
    let creamery = family == Some(Family::Creamery);
    // The form to build: the one picked, or the one the country usually builds, or the first.
    let habit = family.and_then(|family| session.preferred_form(province, family));
    let form = [state.form, habit]
        .into_iter()
        .flatten()
        .find(|form| members.iter().any(|info| info.building == *form))
        .unwrap_or(members[0].building);
    // A bakery's forms are its subtypes, with the bread picked after. A mine's subtypes are its ores, offered
    // in either form.
    let info = members
        .iter()
        .copied()
        .find(|info| bakery && info.building == form)
        .unwrap_or(members[0]);
    let shown: Vec<Building> = if bakery {
        vec![form]
    } else {
        buildings_of(members)
    };
    // Public works and substations make nothing, so they have no subtypes.
    let subtyped = shown.iter().any(|&building| {
        session
            .catalogue()
            .extractable_by(building)
            .next()
            .is_some()
    });

    egui::Frame::new()
        .fill(theme::panel_raised())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_buttons(ui);
            widgets::caption(ui, &tr!("buildings.build_card.build_more"));
            ui.add_space(6.0);
            if members.len() > 1 {
                widgets::caption(
                    ui,
                    &if bakery {
                        tr!("buildings.build_card.building_subtype")
                    } else {
                        tr!("buildings.build_card.dug_as")
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    for member in members {
                        let name = member.building.form_name().unwrap_or_default();
                        let hover = if habit == Some(member.building) {
                            tr!(
                                "buildings.build_card.usual_form",
                                blurb = widgets::blurb(member.building)
                            )
                        } else {
                            widgets::blurb(member.building)
                        };
                        if ui
                            .add(egui::Button::selectable(member.building == form, name))
                            .on_hover_text(hover)
                            .clicked()
                        {
                            state.form = Some(member.building);
                        }
                    }
                });
                ui.add_space(4.0);
            }
            // How much of the pool it draws on is already used.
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
            ui.add_space(8.0);

            if !subtyped {
                plain_build(ui, session, state, actions, province, treasury, info);
                return;
            }
            let offers = session.subtype_offers(province, &shown, Some(form));
            if offers.is_empty() {
                widgets::caption(ui, &tr!("buildings.set_list.nothing_this_ground_will_give"));
                return;
            }
            let picked = state
                .subtype
                .as_ref()
                .and_then(|(_, good)| offers.iter().find(|offer| offer.good == *good))
                .or_else(|| offers.iter().find(|offer| offer.room > 0))
                .unwrap_or(&offers[0])
                .clone();
            widgets::caption(
                ui,
                &if creamery {
                    tr!("buildings.build_card.what_it_makes")
                } else if bakery {
                    tr!("buildings.build_card.what_it_bakes")
                } else {
                    tr!("buildings.build_card.building_subtype")
                },
            );
            if creamery {
                widgets::caption(ui, &tr!("buildings.build_card.cheeses_of_one_place"));
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for offer in &offers {
                    let chosen = offer.good == picked.good && offer.building == picked.building;
                    let response = ui.add_enabled(
                        offer.room > 0,
                        egui::Button::selectable(chosen, offer_name(offer)).small(),
                    );
                    if response
                        .on_hover_text(offer_hover(offer))
                        .on_disabled_hover_text(tr!("buildings.build_card.no_room"))
                        .clicked()
                    {
                        state.subtype = Some((offer.building, offer.good.clone()));
                    }
                }
            });
            ui.add_space(8.0);
            let affordable_one = treasury.covers(picked.price);
            let room = room_word(picked.room);
            price_line(ui, offer_price(&picked), affordable_one, room);
            materials_line(
                ui,
                &session.materials_for(province, picked.building, Some(&picked.good)),
            );
            if !picked.ways.is_empty() {
                widgets::caption(
                    ui,
                    &tr!("buildings.build_card.worked_with_usual", ways = picked.ways),
                );
            }
            ui.add_space(6.0);
            if picked.building == Building::Pipeline {
                pipeline_buttons(ui, session, actions, province, treasury, &picked);
                return;
            }
            let count = quantity_row(ui, state, most(picked.room, picked.price, treasury));
            let reason = if picked.room == 0 {
                Some(tr!("buildings.build_card.no_room"))
            } else if !affordable_one {
                Some(tr!(
                    "buildings.build_card.one_costs_price_treasury_has",
                    price = picked.price,
                    treasury = treasury
                ))
            } else {
                None
            };
            let label = tr!(
                "buildings.build_card.build_count_subtype_total",
                count = count,
                name = offer_name(&picked),
                total = picked.price * count
            );
            if build_button(ui, label, reason) {
                actions.push(Action::BuildSubtype(
                    province,
                    picked.building,
                    picked.good.clone(),
                    count,
                ));
            }
        });
}

/// The build controls of a building with no subtypes.
fn plain_build(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    treasury: moc_core::Money,
    info: &BuildInfo,
) {
    let affordable_one = treasury.covers(info.price);
    let word = if info.homestead {
        (tr!("buildings.build_card.one_at_a_time"), theme::warn())
    } else if info.room == u32::MAX {
        (tr!("buildings.build_card.no_limit"), theme::text_dim())
    } else if info.room > 0 {
        room_word(info.room)
    } else if info.beyond > 0 {
        (tr!("buildings.build_card.at_safe_limit"), theme::warn())
    } else {
        (tr!("buildings.build_card.no_room"), theme::danger())
    };
    price_line(
        ui,
        tr!("buildings.build_card.price_each", price = info.price),
        affordable_one,
        word,
    );
    materials_line(ui, &session.materials_for(province, info.building, None));
    ui.add_space(6.0);
    if info.building == Building::Substation {
        substation_buttons(ui, session, actions, province, info, affordable_one);
        return;
    }
    let count = quantity_row(ui, state, info.most(treasury));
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
    let label = tr!(
        "buildings.build_card.build_count_total",
        count = count,
        total = info.price * count
    );
    if build_button(ui, label, reason) {
        actions.push(Action::Build(province, info.building, count));
    }
}

/// A subtype's name on its button: what it makes, and for a mine which way it would be dug.
fn offer_name(offer: &SubtypeOffer) -> String {
    match offer.building.form_name() {
        Some(form) if offer.building.family() == Some(Family::Mine) => tr!(
            "buildings.subtype.name_form",
            name = offer.name,
            form = form
        ),
        _ => offer.name.clone(),
    }
}

/// What one of a subtype costs, how long it would take, and what it would be worked with.
fn offer_hover(offer: &SubtypeOffer) -> String {
    let price = offer_price(offer);
    if offer.ways.is_empty() {
        price
    } else {
        tr!(
            "buildings.build_card.built_with",
            price = price,
            ways = offer.ways
        )
    }
}

fn offer_price(offer: &SubtypeOffer) -> String {
    if offer.weeks == u32::MAX {
        tr!("buildings.build_card.price_each", price = offer.price)
    } else {
        tr!(
            "buildings.build_card.price_each_weeks",
            price = offer.price,
            weeks = offer.weeks
        )
    }
}

fn room_word(room: u32) -> (String, egui::Color32) {
    if room == 0 {
        (tr!("buildings.build_card.no_room"), theme::danger())
    } else if room > 100_000 {
        (tr!("buildings.build_card.no_limit"), theme::text_dim())
    } else {
        (
            tr!("buildings.build_card.room_room", room = room),
            theme::good(),
        )
    }
}

/// What one takes to build besides money and labour, and whether anything is there to supply it.
fn materials_line(ui: &mut egui::Ui, materials: &[Material]) {
    if materials.is_empty() {
        return;
    }
    let items: Vec<String> = materials
        .iter()
        .map(|material| {
            tr!(
                "buildings.materials.item",
                amount = moc_core::i18n::number(f64::from(material.amount), 0),
                good = material.name
            )
        })
        .collect();
    widgets::caption(
        ui,
        &tr!(
            "buildings.materials.needs",
            list = items.join(&tr!("buildings.materials.separator"))
        ),
    );
    let missing: Vec<&str> = materials
        .iter()
        .filter(|material| !material.supplied)
        .map(|material| material.name.as_str())
        .collect();
    if !missing.is_empty() {
        ui.label(
            egui::RichText::new(tr!(
                "buildings.materials.none_to_be_had",
                list = missing.join(&tr!("buildings.materials.separator"))
            ))
            .size(12.5)
            .color(theme::warn()),
        );
    }
}

/// The price on the left, the room left on the right.
fn price_line(ui: &mut egui::Ui, price: String, affordable: bool, room: (String, egui::Color32)) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(price)
                .size(14.0)
                .color(if affordable {
                    theme::text()
                } else {
                    theme::danger()
                })
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(room.0).size(13.0).color(room.1));
        });
    });
}

/// How many could be put up right now: what there is room for, and what the treasury can pay.
fn most(room: u32, price: moc_core::Money, treasury: moc_core::Money) -> u32 {
    let by_money = if price.0 <= 0 {
        u32::MAX
    } else {
        u32::try_from(treasury.0.max(0) / price.0).unwrap_or(u32::MAX)
    };
    room.min(by_money)
}

/// How many: a number to type or drag, and the usual ones to jump to.
fn quantity_row(ui: &mut egui::Ui, state: &mut BuildingState, most: u32) -> u32 {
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
    state.quantity.clamp(1, most.max(1))
}

/// The wide button that lays the order out, with why not underneath when it cannot.
fn build_button(ui: &mut egui::Ui, label: String, reason: Option<String>) -> bool {
    ui.add_space(4.0);
    let build = ui.add_enabled(
        reason.is_none(),
        egui::Button::new(egui::RichText::new(label).size(16.0).strong())
            .fill(if reason.is_none() {
                theme::accent().gamma_multiply(0.55)
            } else {
                theme::panel()
            })
            .wrap()
            .min_size(egui::vec2(ui.available_width(), 36.0)),
    );
    if let Some(reason) = reason {
        ui.label(
            egui::RichText::new(reason)
                .size(12.5)
                .color(theme::danger()),
        );
    }
    build.clicked()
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

/// A pipeline is laid toward another province, so it is ordered by the line, not by the number; under the button
/// are the lines that start or end here.
fn pipeline_buttons(
    ui: &mut egui::Ui,
    session: &GameSession,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    treasury: moc_core::Money,
    picked: &SubtypeOffer,
) {
    ui.label(
        egui::RichText::new(tr!(
            "buildings.pipeline.per_section",
            km = moc_core::i18n::integer(moc_core::pipeline::SECTION_KM as i64)
        ))
        .size(12.5)
        .color(theme::text_dim()),
    );
    if matches!(session.placing_pipeline, Some((from, _)) if from == province) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(tr!("buildings.pipeline.click_map"))
                    .size(13.0)
                    .color(theme::accent()),
            );
            if ui.button(tr!("buildings.pipeline.cancel")).clicked() {
                actions.push(Action::CancelPlacing);
            }
        });
    } else {
        let reason = (!treasury.covers(picked.price)).then(|| {
            tr!(
                "buildings.build_card.one_costs_price_treasury_has",
                price = picked.price,
                treasury = treasury
            )
        });
        if build_button(ui, tr!("buildings.pipeline.lay"), reason) {
            actions.push(Action::LayPipeline(province, picked.good.clone()));
        }
        widgets::caption(ui, &tr!("buildings.pipeline.lay_hint"));
    }
    ui.add_space(8.0);
    widgets::caption(ui, &tr!("buildings.pipeline.lines_here"));
    let lines = session.pipelines_at(province);
    if lines.is_empty() {
        widgets::caption(ui, &tr!("buildings.pipeline.none_here"));
    }
    for line in lines {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(tr!(
                    "buildings.pipeline.line",
                    name = line.name,
                    other = line.other
                ))
                .size(13.0),
            );
            let (state, color) = if line.working {
                (tr!("buildings.pipeline.carrying"), theme::good())
            } else if line.standing < line.sections {
                (
                    tr!(
                        "buildings.pipeline.building",
                        done = line.standing,
                        total = line.sections
                    ),
                    theme::warn(),
                )
            } else {
                (tr!("buildings.pipeline.cut"), theme::danger())
            };
            ui.label(egui::RichText::new(state).size(12.0).color(color));
            if ui
                .small_button(tr!("buildings.pipeline.remove"))
                .on_hover_text(tr!("buildings.pipeline.remove_hint"))
                .clicked()
            {
                actions.push(Action::RemovePipeline(line.index));
            }
        });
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
                widgets::caption(
                    ui,
                    &match building.form_name() {
                        Some(form) => tr!(
                            "buildings.standing_card.standing_here_form",
                            form = form.to_uppercase()
                        ),
                        None => tr!("buildings.standing_card.standing_here"),
                    },
                );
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
            owners_list(ui, session, state, actions, province, building);
            if building == Building::Canal {
                for canal in session.canals_at(province) {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(&canal.name)
                            .font(theme::strong(15.0))
                            .color(theme::text()),
                    );
                    widgets::caption(
                        ui,
                        tr!(
                            "buildings.canal.opened_and_workers",
                            year = canal.opened,
                            workers = moc_core::i18n::count(u64::from(canal.workers))
                        ),
                    );
                }
                return;
            }
            // A pipeline's sections are its lines', which are listed and taken up under "build more".
            if building == Building::Pipeline {
                return;
            }
            let idle = if building == Building::Substation {
                0
            } else {
                session.idle_count(province, building)
            };
            // A depot runs itself.
            if building == Building::FreightDepot {
                return;
            }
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
    let options = session.switch_options(province, building);
    if options.is_empty() {
        widgets::caption(ui, &tr!("buildings.set_list.nothing_this_ground_will_give"));
        return;
    }
    widgets::caption(ui, tr!("buildings.set_list.set_all_idle_idle", idle = idle));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (to, key, name) in options {
            let label = target_name(building, to, &name);
            let switch = SwitchTo {
                building: to,
                good: key,
                ways: None,
            };
            let hover = match session.switch_quote(province, building, "", &switch) {
                Some((price, weeks)) if weeks != u32::MAX => tr!(
                    "buildings.set_list.switch_idle_to_name",
                    idle = idle,
                    name = label,
                    price = price * idle,
                    weeks = weeks
                ),
                _ => label.clone(),
            };
            if ui.add(raised_button(label)).on_hover_text(hover).clicked() {
                actions.push(Action::SwitchSubtype(
                    province,
                    building,
                    GroupRef::default(),
                    switch,
                    idle,
                ));
            }
        }
    });
}

/// What a switch leads to, naming the form when it is the other one of the family.
fn target_name(from: Building, to: Building, name: &str) -> String {
    match to.form_name() {
        Some(form) if to != from => tr!("buildings.subtype.name_form", name = name, form = form),
        _ => name.to_owned(),
    }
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
                let mut hover = match &option.needs {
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
                if option.build.0 > 0 && !option.current && option.weeks != u32::MAX {
                    hover = tr!(
                        "buildings.modes_list.putting_in",
                        about = hover,
                        price = option.build,
                        weeks = option.weeks
                    );
                }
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
/// What companies may build with in this state, for the player to set apart from the country's setting, and what
/// they have under way in this province.
fn companies_here(
    ui: &mut egui::Ui,
    session: &GameSession,
    details: &crate::session::SelectionDetails<'_>,
    actions: &mut Vec<Action>,
) {
    let province = details.province;
    if session.is_ours(province)
        && let Some((state, _)) = session.holding_at(province)
        && let Some(report) = session.construction_report()
    {
        let labour = details.industry.labour;
        let own = session.state_company_building(state.0);
        let mut ticked = own.is_some();
        if ui
            .checkbox(&mut ticked, tr!("buildings.companies.own_setting"))
            .on_hover_text(tr!("buildings.companies.own_setting_hover"))
            .changed()
        {
            // It starts from what the country's setting comes to here.
            let start = match report.national {
                Allotment::Share(share) => Allotment::Share(share),
                Allotment::Amount(amount) => {
                    Allotment::Amount((amount * labour / report.labour.max(1.0)).round())
                }
            };
            actions.push(Action::SetStateCompanyBuilding(
                state.0,
                ticked.then_some(start),
            ));
        }
        if let Some(own) = own
            && let Some(allotment) = super::economy::allotment_controls(ui, own, labour)
        {
            actions.push(Action::SetStateCompanyBuilding(state.0, Some(allotment)));
        }
    }
    let works = session.company_works(province);
    if !works.is_empty() {
        ui.add_space(4.0);
        widgets::caption(ui, &tr!("buildings.companies.building_here"));
        for (company, what, count) in works {
            ui.label(
                egui::RichText::new(tr!(
                    "buildings.companies.work",
                    name = company,
                    what = what,
                    count = count
                ))
                .size(12.0)
                .color(theme::text_dim()),
            );
        }
    }
}

/// Whose they are: the state and each company, for every building subtype and for all of them together. In the
/// player's own provinces they can be bought from a company and put up for sale to one.
fn owners_list(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
) {
    let lines = session.building_owners(province, building);
    let ours = session.is_ours(province);
    let any_company = lines.iter().any(|line| !line.companies.is_empty());
    // Where only the state holds them there is nothing to tell apart.
    if any_company {
        ui.add_space(4.0);
        widgets::caption(ui, &tr!("buildings.owners.heading"));
        for line in &lines {
            let mut owners = Vec::new();
            if line.state > 0 {
                owners.push(tr!("buildings.owners.state", count = line.state));
            }
            owners.extend(line.companies.iter().map(|owner| {
                tr!(
                    "buildings.owners.company",
                    name = owner.name.clone(),
                    count = owner.count
                )
            }));
            ui.label(
                egui::RichText::new(tr!(
                    "buildings.owners.line",
                    what = line.what.clone(),
                    owners = owners.join(&tr!("buildings.owners.between"))
                ))
                .size(12.0)
                .color(theme::text_dim()),
            );
        }
        if lines.iter().all(|line| line.state == 0) {
            widgets::caption(ui, &tr!("buildings.owners.none_are_yours"));
        }
    }
    if !ours || lines.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(egui::RichText::new(tr!("buildings.owners.trade")).size(12.0))
        .id_salt(("trade", building.key()))
        .show(ui, |ui| {
            for line in &lines {
                let Some(good) = line.lot else {
                    continue;
                };
                widgets::caption(
                    ui,
                    &tr!(
                        "buildings.owners.worth",
                        what = line.what.clone(),
                        price = moc_core::Money(line.worth).digits()
                    ),
                );
                for owner in &line.companies {
                    ui.label(
                        egui::RichText::new(tr!(
                            "buildings.owners.company",
                            name = owner.name.clone(),
                            count = owner.count
                        ))
                        .size(12.0),
                    );
                    ui.horizontal_wrapped(|ui| {
                        let price = state.offers.entry((good, owner.id)).or_insert(line.worth);
                        ui.add(
                            egui::DragValue::new(price)
                                .range(0..=i64::MAX)
                                .speed((line.worth as f64 / 200.0).max(1.0)),
                        )
                        .on_hover_text(tr!("buildings.owners.price_hover"));
                        let price = *price;
                        let offer = |count| Action::OfferForBuildings {
                            province,
                            building,
                            good,
                            company: owner.id,
                            count,
                            price,
                        };
                        if ui.button(tr!("buildings.owners.buy_one")).clicked() {
                            actions.push(offer(1));
                        }
                        if owner.count > 1
                            && ui
                                .button(tr!("buildings.owners.buy_all", count = owner.count))
                                .clicked()
                        {
                            actions.push(offer(owner.count));
                        }
                    });
                }
                if line.state > 0 {
                    let sale = |count| Action::OfferBuildingsForSale {
                        province,
                        building,
                        good,
                        count,
                    };
                    ui.horizontal_wrapped(|ui| {
                        if line.on_sale > 0 {
                            widgets::caption(
                                ui,
                                &tr!("buildings.owners.on_sale", count = line.on_sale),
                            );
                        }
                        if line.on_sale < line.state
                            && ui
                                .button(tr!("buildings.owners.sell_one"))
                                .on_hover_text(tr!("buildings.owners.sell_hover"))
                                .clicked()
                        {
                            actions.push(sale(line.on_sale + 1));
                        }
                        if line.on_sale > 0
                            && ui.button(tr!("buildings.owners.take_back")).clicked()
                        {
                            actions.push(sale(0));
                        }
                    });
                }
            }
        });
    if let Some(reply) = &session.offer_reply
        && reply.province == province
        && reply.building == building
    {
        ui.label(
            egui::RichText::new(&reply.text)
                .size(12.0)
                .color(theme::info()),
        );
    }
}

fn groups_panel(
    ui: &mut egui::Ui,
    session: &GameSession,
    state: &mut BuildingState,
    actions: &mut Vec<Action>,
    province: moc_map::ProvinceId,
    building: Building,
) {
    let groups = session.building_groups(province, building);
    let options = session.switch_options(province, building);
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
                                to: group.good.clone().map(|good| (building, good)),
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
                                        Some((to, key)) => options
                                            .iter()
                                            .find(|(member, candidate, _)| {
                                                member == to && candidate == key
                                            })
                                            .map_or_else(
                                                || key.clone(),
                                                |(_, _, name)| target_name(building, *to, name),
                                            ),
                                        None => tr!("buildings.groups_panel.idle"),
                                    };
                                    let before = draft.to.clone();
                                    egui::ComboBox::from_id_salt(("split to", building.key()))
                                        .selected_text(chosen)
                                        .show_ui(ui, |ui| {
                                            if group.good.is_some() {
                                                ui.selectable_value(&mut draft.to, None, tr!("buildings.groups_panel.idle_2"));
                                            }
                                            for (to, key, name) in &options {
                                                ui.selectable_value(
                                                    &mut draft.to,
                                                    Some((*to, key.clone())),
                                                    target_name(building, *to, name),
                                                );
                                            }
                                        });
                                    // A different thing starts worked the plain way.
                                    if draft.to != before {
                                        draft.ways.clear();
                                    }
                                });
                                // How they are worked there: one choice for each way the building has.
                                if let Some((to, good)) = draft.to.clone() {
                                    for axis in session.ways_for(province, to, &good) {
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
                                let other_form = draft
                                    .to
                                    .as_ref()
                                    .map(|(to, _)| *to)
                                    .filter(|to| *to != building);
                                let ready = other_form.is_some()
                                    || (target != here
                                        && !(group.good.is_none() && draft.to.is_none()));
                                // Say what it takes, where it takes construction.
                                if let Some((to, good)) = &draft.to
                                    && ready
                                {
                                    let switching =
                                        *to != building || group.good.as_ref() != Some(good);
                                    let quote = if switching {
                                        let switch = SwitchTo {
                                            building: *to,
                                            good: good.clone(),
                                            ways: Some(target.modes.clone()),
                                        };
                                        session.switch_quote(
                                            province,
                                            building,
                                            &here.modes,
                                            &switch,
                                        )
                                    } else {
                                        session.methods_quote(
                                            province,
                                            building,
                                            good,
                                            &here.modes,
                                            &target.modes,
                                        )
                                    };
                                    if let Some((price, weeks)) = quote
                                        && weeks != u32::MAX
                                    {
                                        let price = price * draft.count;
                                        widgets::caption(
                                            ui,
                                            &if switching {
                                                tr!(
                                                    "buildings.groups_panel.switch_quote",
                                                    price = price,
                                                    weeks = weeks
                                                )
                                            } else {
                                                tr!(
                                                    "buildings.groups_panel.install_quote",
                                                    price = price,
                                                    weeks = weeks
                                                )
                                            },
                                        );
                                    }
                                }
                                if ui
                                    .add_enabled(
                                        ready,
                                        egui::Button::new(tr!("buildings.groups_panel.move_2"))
                                            .min_size(egui::vec2(ui.available_width(), 28.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(match (other_form, target.good.clone()) {
                                        (Some(to), Some(good)) => Action::SwitchSubtype(
                                            province,
                                            building,
                                            here.clone(),
                                            SwitchTo {
                                                building: to,
                                                good,
                                                ways: Some(target.modes),
                                            },
                                            draft.count,
                                        ),
                                        _ => Action::MoveBuildings(
                                            province,
                                            building,
                                            here.clone(),
                                            target,
                                            draft.count,
                                        ),
                                    });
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
    /// The kind and good key of what they go to, or `None` for idle.
    to: Option<(Building, String)>,
    /// The ways of working they go to, as mode keys. The plain way of a choice is not here.
    ways: Vec<String>,
}

impl SplitDraft {
    /// The group the buildings would join as things stand.
    fn target(&self) -> GroupRef {
        GroupRef {
            good: self.to.as_ref().map(|(_, good)| good.clone()),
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
