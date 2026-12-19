//! The Buildings tab of the province panel: a list of every kind of building, and, once one
//! is picked, a page of its own with everything to do with it: building more, and setting,
//! dividing and working what is standing.

use moc_core::Building;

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
            &format!("Treasury {}", details.industry.treasury),
            if details.industry.treasury.is_negative() {
                theme::danger()
            } else {
                theme::accent()
            },
        );
        if !details.industry.taxes.is_zero() {
            widgets::chip(
                ui,
                &format!("Taxes +{} a week", details.industry.taxes),
                theme::info(),
            );
        }
        if labour <= 0.0 {
            widgets::chip(
                ui,
                "no construction: no capital or public works",
                theme::danger(),
            );
        } else if details.industry.sites > 0 {
            widgets::chip(
                ui,
                &format!("{labour:.0} labour across {} sites", details.industry.sites),
                theme::info(),
            );
        } else {
            widgets::chip(ui, &format!("{labour:.0} labour"), theme::info());
        }
    });
    ui.add_space(6.0);

    let infos = build_infos(session, details);
    let province = details.province;
    let sections: [(&str, Vec<&BuildInfo>); 3] = [
        (
            "BUILT HERE",
            infos.iter().filter(|info| info.standing > 0).collect(),
        ),
        (
            "CAN BUILD",
            infos
                .iter()
                .filter(|info| info.standing == 0 && info.usable())
                .collect(),
        ),
        (
            "NO ROOM HERE",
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
        widgets::caption(ui, "Nothing built here yet. Pick a building to put one up.");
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
                    format!("{} idle", group.count)
                } else {
                    format!("{} \u{d7} {}", group.count, group.name)
                }
            })
            .collect();
        parts.join("  \u{b7}  ")
    } else if info.room == u32::MAX {
        "no limit here".to_owned()
    } else if info.room > 0 {
        format!("room for {}", info.room)
    } else if info.beyond > 0 {
        "at the safe limit".to_owned()
    } else {
        info.note.clone()
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(
        info.building.name(),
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
        format!("\u{d7} {}", info.standing)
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
        widgets::chip(ui, category, color);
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
            .add_sized([110.0, 26.0], egui::Button::new("< Buildings"))
            .on_hover_text("Back to the list of buildings")
            .clicked()
        {
            state.close();
            to = BackTo::List;
        }
        if ui
            .add_sized([84.0, 26.0], egui::Button::new("Overview"))
            .on_hover_text(format!("Back to {province_name}"))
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
                format!(
                    "{} of {} farmland used",
                    industry.land_used, industry.pools.productive_land
                ),
                Some((industry.land_used, industry.pools.productive_land)),
            ),
            Building::Fishery => (
                marine_free,
                if industry.pools.marine_space == 0 {
                    "landlocked: nowhere to fish".to_owned()
                } else {
                    format!(
                        "{} of {} coast used",
                        industry.marine_used, industry.pools.marine_space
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
                    .find(|(name, level)| name != "Wood" && *level < 0.6);
                (
                    // Empty country is not huntable country. A post with nothing in range
                    // would be buildable and impossible to specialise to anything.
                    if industry.game == 0 { 0 } else { wild_free },
                    if industry.game == 0 {
                        "nothing worth hunting here".to_owned()
                    } else if let Some((name, level)) = thinned {
                        format!(
                            "{} of {} sustainable \u{b7} {name} down to {:.0}%",
                            industry.wilderness_used,
                            industry.pools.wilderness,
                            level * 100.0
                        )
                    } else if industry.over_hunting > 0 {
                        format!(
                            "{} posts over what the land bears \u{b7} the game here is being hunted out",
                            industry.over_hunting
                        )
                    } else {
                        format!(
                            "{} of {} sustainable \u{b7} {} species",
                            industry.wilderness_used, industry.pools.wilderness, industry.game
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
                    .find(|(name, _)| name == "Wood")
                    .map(|(_, level)| *level);
                (
                    forest.saturating_sub(standing),
                    if forest == 0 {
                        "no forest here".to_owned()
                    } else if let Some(level) = left {
                        format!(
                            "{standing} of {forest} forest used \u{b7} {:.0}% of the trees left",
                            level * 100.0
                        )
                    } else {
                        format!("{standing} of {forest} forest used")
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
                        "nothing here this can work".to_owned()
                    } else {
                        format!("{standing} of {capacity} deposit slots used")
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
                        "no harbour here: a port needs a coast".to_owned()
                    } else {
                        let (here, whole) =
                            session.trade_here(details.province).unwrap_or_default();
                        format!(
                            "{standing_here} of {harbour} berths used \u{b7} {here:.1} trade capacity here, {whole:.1} in the state"
                        )
                    },
                    Some((standing_here, harbour)),
                )
            }
            // These run on what is brought to them, not on anything the map has, so there
            // is no ceiling to show. What stops a thousandth is the price.
            Building::OilPress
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
                    Building::PublicWorks => "adds labour to the whole state".to_owned(),
                    Building::School => "teaches whoever is a level below".to_owned(),
                    Building::Substation => {
                        let power = session.power_here(details.province);
                        format!(
                            "{} levels pass {:.0} a week; wired to {}",
                            power.levels,
                            power.capacity,
                            if power.links.is_empty() {
                                "nothing yet".to_owned()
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
                            format!(
                                "electricity here {:.1} a unit; {:.0} wanted, {:.0} to use",
                                power.price, power.wanted, power.made
                            )
                        } else {
                            "limited by its inputs, not the map".to_owned()
                        }
                    }
                    _ => "limited by its inputs, not the map".to_owned(),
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
            widgets::caption(ui, "BUILD MORE");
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
                        format!("then {} more, against the herd", info.beyond)
                    } else {
                        format!("{} more, against the herd", info.beyond)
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
                        egui::RichText::new(format!(
                            "{} being built, the nearest {:.0}% done",
                            under_way.len(),
                            best * 100.0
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
                ("no limit".to_owned(), theme::text_dim())
            } else if info.room > 0 {
                (format!("room for {}", info.room), theme::good())
            } else if info.beyond > 0 {
                ("at the safe limit".to_owned(), theme::warn())
            } else {
                ("no room".to_owned(), theme::danger())
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} each", info.price))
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
                ui.label("How many");
                ui.add(
                    egui::DragValue::new(&mut state.quantity)
                        .range(1..=most.max(1))
                        .speed(0.2)
                        .suffix(" \u{d7}"),
                )
                .on_hover_text("Drag, or click and type");
                for jump in [5u32, 10] {
                    if ui
                        .add_enabled(most >= jump, raised_button(jump.to_string()))
                        .on_hover_text(format!("Build {jump}"))
                        .clicked()
                    {
                        state.quantity = jump;
                    }
                }
                if ui
                    .add_enabled(most > 1, raised_button("Max".to_owned()))
                    .on_hover_text("As many as there is room and money for")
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
                Some(format!(
                    "One costs {}, and the treasury has {treasury}.",
                    info.price
                ))
            } else {
                None
            };
            ui.add_space(4.0);
            let build = ui.add_enabled(
                reason.is_none(),
                egui::Button::new(
                    egui::RichText::new(format!("Build {count}  \u{b7}  {total}"))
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
                egui::RichText::new("Click a neighbouring province on the map")
                    .size(13.0)
                    .color(theme::accent()),
            );
            if ui.button("Cancel").clicked() {
                actions.push(Action::CancelPlacing);
            }
        });
        return;
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(buildable, egui::Button::new("Wire to a neighbour\u{2026}"))
            .on_hover_text("Choose the neighbouring province to wire it to")
            .clicked()
        {
            actions.push(Action::PlaceSubstation(province));
        }
        // Capacity on a line that is already there needs no new direction.
        if !session.power_neighbours(province).is_empty()
            && ui
                .add_enabled(buildable, egui::Button::new("Add a level"))
                .on_hover_text("Another level on the lines already here")
                .clicked()
        {
            actions.push(Action::Build(province, Building::Substation, 1));
        }
    });
    if !affordable {
        ui.label(
            egui::RichText::new(format!("One costs {}.", info.price))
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
                widgets::caption(ui, "STANDING HERE");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("\u{d7} {}", info.standing))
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
                            egui::RichText::new(format!("{} idle", group.count))
                                .size(13.0)
                                .color(theme::text_dim()),
                        );
                        widgets::caption(ui, "not set to anything yet");
                    } else {
                        widgets::dot(ui, color);
                        ui.label(
                            egui::RichText::new(format!("{} \u{d7} {}", group.count, group.name))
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
                        .add(raised_button(format!("Set {idle} idle")))
                        .on_hover_text("Choose what the idle ones make")
                        .clicked()
                {
                    state.expanded = (state.expanded != Some(building)).then_some(building);
                }
                // Splitting what they make between several things, and putting it back
                // together.
                if building != Building::Substation
                    && !groups.is_empty()
                    && ui
                        .add(raised_button("Groups".to_owned()))
                        .on_hover_text(
                            "Split these buildings between things or ways of working, adjust \
                             them or merge them",
                        )
                        .clicked()
                {
                    state.groups_open = (state.groups_open != Some(building)).then_some(building);
                    state.split = None;
                }
                // How the buildings are worked, for the kinds that have more than one way.
                if !session.mode_groups(province, building).is_empty()
                    && ui
                        .add(raised_button("Ways of working".to_owned()))
                        .on_hover_text("How all of these buildings are worked")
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
        widgets::caption(ui, "Nothing this ground will give.");
        return;
    }
    widgets::caption(ui, format!("Set all {idle} idle to:"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (key, name) in options {
            if ui
                .add(raised_button(name.clone()))
                .on_hover_text(format!("Set the {idle} idle ones to {name}"))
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
            format!("{} \u{d7} {}", group.count, group.good_name)
        } else {
            format!(
                "{} \u{d7} {} \u{b7} {}",
                group.count, group.good_name, group.axis
            )
        };
        ui.label(egui::RichText::new(base).size(13.0).strong());
        if group.mixed {
            widgets::caption(ui, "worked differently: pick one to make them alike");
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
                        format!("{}\n{}\nNeeds {tech}", option.description, option.summary)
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
                egui::RichText::new(format!(
                    "wired to {}",
                    session.province_name(other).unwrap_or("?")
                ))
                .size(13.0),
            );
            if redirecting == Some((province, other)) {
                ui.label(
                    egui::RichText::new("click a province")
                        .size(12.0)
                        .color(theme::accent()),
                );
                if ui.small_button("Cancel").clicked() {
                    actions.push(Action::CancelPlacing);
                }
            } else {
                if ui
                    .small_button("Redirect")
                    .on_hover_text("Run this line to another neighbouring province")
                    .clicked()
                {
                    actions.push(Action::RedirectLink(province, other));
                }
                if ui
                    .small_button("Remove")
                    .on_hover_text("Take this line out of the grid")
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
            format!("{} \u{d7} {}", group.count, group.name)
        } else {
            format!(
                "{} \u{d7} {} \u{b7} {}",
                group.count, group.name, group.ways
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
                                egui::RichText::new("In this group")
                                    .size(12.5)
                                    .color(theme::text_dim()),
                            );
                            if ui
                                .add(egui::Button::new("\u{2212}").min_size(egui::vec2(28.0, 24.0)))
                                .on_hover_text("Take one out of this group, to idle")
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
                                .on_hover_text("Put one idle building into this group")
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
                        let label = if splitting { "Cancel" } else { "Split\u{2026}" };
                        if ui
                            .add(raised_button(label.to_owned()))
                            .on_hover_text(
                                "Move some of these to something else, or work them another way",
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
                            .selected_text("Merge into\u{2026}")
                            .show_ui(ui, |ui| {
                                for other in others {
                                    if ui
                                        .selectable_label(false, label_of(other))
                                        .on_hover_text(
                                            "Move every building of this group there, to be worked \
                                             as that group is",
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
                                    ui.label("Move");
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
                                        None => "Idle".to_owned(),
                                    };
                                    let before = draft.to.clone();
                                    egui::ComboBox::from_id_salt(("split to", building.key()))
                                        .selected_text(chosen)
                                        .show_ui(ui, |ui| {
                                            if group.good.is_some() {
                                                ui.selectable_value(&mut draft.to, None, "Idle");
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
                                                "worked by"
                                            } else {
                                                &axis.axis
                                            });
                                            egui::ComboBox::from_id_salt((
                                                "split ways",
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
                                                            Some(tech) => format!(
                                                                "{}\n{}\nNeeds {tech}",
                                                                option.description, option.summary
                                                            ),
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
                                                            .on_disabled_hover_text(format!(
                                                                "Needs {}",
                                                                option
                                                                    .needs
                                                                    .clone()
                                                                    .unwrap_or_default()
                                                            ));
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
                                        egui::Button::new("Move")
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
            egui::RichText::new("Subsidy")
                .size(12.5)
                .color(theme::text_dim()),
        );
        ui.label(
            egui::RichText::new(if covered == 0 {
                "none".to_owned()
            } else {
                format!("{covered} of {} paid {:.0}%", group.count, rate * 100.0)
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
            .on_hover_text("Subsidise one building fewer in this group")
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
            .on_hover_text(
                "Have the treasury pay a share of the value of what one more building here makes. \
                 It helps people (dearer to run, cheaper to buy) and costs the treasury.",
            )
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
        .on_hover_text("The share of the value of what they make that the treasury pays");
        if covered > 0
            && ui
                .add(raised_button("Set rate".to_owned()))
                .on_hover_text("Change the rate on those already subsidised")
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
