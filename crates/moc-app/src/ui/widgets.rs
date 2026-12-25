//! Small drawing helpers shared by the panels: sections, meters, bars, chips.
//!
//! Everything here is drawn from shapes rather than glyphs. The bundled fonts have no
//! icon characters, and one that is missing shows as an empty box, so a dot is a
//! circle and a bar is a rectangle.

use egui::{Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Ui, vec2};
use moc_core::Building;
use moc_core::tr;

use super::theme;

/// A game colour as egui's.
pub fn rgb(color: moc_core::Color) -> Color32 {
    theme::adapt(Color32::from_rgb(color.0[0], color.0[1], color.0[2]))
}

/// A collapsible section with a small accent heading.
pub fn section(ui: &mut Ui, id: &str, title: &str, open: bool, add_contents: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    egui::CollapsingHeader::new(
        RichText::new(title.to_uppercase())
            .font(theme::strong(12.0))
            .color(theme::accent()),
    )
    .id_salt(id)
    .default_open(open)
    .show(ui, |ui| {
        ui.add_space(2.0);
        add_contents(ui);
    });
}

/// A label on the left and its value on the right.
pub fn stat(ui: &mut Ui, label: &str, value: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(theme::text_dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value.into()).size(14.0).color(theme::text()));
        });
    });
}

/// Small dim text, for the line under a figure.
pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .size(12.0)
            .color(theme::text_dim()),
    );
}

/// A filled dot, as a key to a colour.
pub fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, color);
}

/// A row of `count` small dots, as a quantity at a glance. Right to left, so it lines up with
/// the right edge when drawn in a right-to-left layout.
pub fn pips(ui: &mut Ui, count: usize, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(count.max(1) as f32 * 11.0, 10.0), Sense::hover());
    for index in 0..count {
        let center = egui::pos2(rect.left() + 5.0 + index as f32 * 11.0, rect.center().y);
        ui.painter().circle_filled(center, 3.5, color);
    }
}

/// A bar that is full to `fraction` (0 to 1), as wide as the space it is in.
pub fn meter(ui: &mut Ui, fraction: f32, fill: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    let round = CornerRadius::same(4);
    ui.painter().rect_filled(rect, round, theme::background());
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let filled = Rect::from_min_size(
            rect.min,
            vec2((rect.width() * fraction).max(8.0), rect.height()),
        );
        ui.painter().rect_filled(filled, round, fill);
    }
}

/// A bar divided into coloured parts in proportion to their weights.
pub fn split_bar(ui: &mut Ui, parts: &[(f32, Color32)]) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 12.0), Sense::hover());
    let round = CornerRadius::same(5);
    ui.painter().rect_filled(rect, round, theme::background());
    let total: f32 = parts.iter().map(|(weight, _)| weight.max(0.0)).sum();
    if total <= 0.0 {
        return;
    }
    // Each part is drawn from its start to the end, later parts over earlier, so the
    // rounded ends of the whole bar are never left with a gap.
    let mut covered = 0.0;
    let mut segments = Vec::new();
    for (weight, color) in parts {
        covered += weight.max(0.0);
        segments.push((covered / total, *color));
    }
    for (end, color) in segments.into_iter().rev() {
        let part = Rect::from_min_size(rect.min, vec2(rect.width() * end, rect.height()));
        ui.painter().rect_filled(part, round, color);
    }
}

/// A small rounded label, for a fact worth marking.
pub fn chip(ui: &mut Ui, text: &str, color: Color32) {
    // In a wrapping row a chip that will not fit goes to the next one whole, not squeezed a letter at a time.
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::strong(11.5), color)
        .size()
        .x
        + 18.0;
    if ui.layout().main_wrap() && width > ui.available_size_before_wrap().x {
        ui.end_row();
    }
    egui::Frame::new()
        .fill(color.gamma_multiply(0.20))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.65)))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            // On a light look the tint is too pale to read as writing: darken it toward the ink.
            let ink = if theme::kind().is_dark() {
                color
            } else {
                color.lerp_to_gamma(theme::text(), 0.55)
            };
            ui.add(
                egui::Label::new(RichText::new(text).font(theme::strong(11.5)).color(ink)).extend(),
            );
        });
}

/// What kind of thing a building is, and the colour that stands for it.
pub fn category(building: Building) -> (String, Color32) {
    match building {
        Building::Field
        | Building::Pasture
        | Building::Fishery
        | Building::HuntingPost
        | Building::Apiary
        | Building::LumberCamp => (
            tr!("widgets.category.land"),
            theme::adapt(Color32::from_rgb(120, 164, 98)),
        ),
        Building::SurfaceMine
        | Building::Mineshaft
        | Building::BoreWell
        | Building::OilWell
        | Building::Quarry => (
            tr!("widgets.category.ground"),
            theme::adapt(Color32::from_rgb(184, 146, 104)),
        ),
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
        | Building::Smelter
        | Building::DryDock
        | Building::PublicWorks => (
            tr!("widgets.category.industry"),
            theme::adapt(Color32::from_rgb(208, 128, 72)),
        ),
        Building::FossilPowerPlant
        | Building::RenewablePowerPlant
        | Building::NuclearPowerPlant
        | Building::Substation => (
            tr!("widgets.category.power"),
            theme::adapt(Color32::from_rgb(226, 198, 84)),
        ),
        Building::Port | Building::FreightDepot | Building::Pipeline | Building::Canal => (
            tr!("widgets.category.trade"),
            theme::adapt(Color32::from_rgb(92, 150, 196)),
        ),
        Building::Housing => (
            tr!("widgets.category.living"),
            theme::adapt(Color32::from_rgb(196, 116, 140)),
        ),
        Building::School => (
            tr!("widgets.category.learning"),
            theme::adapt(Color32::from_rgb(156, 124, 204)),
        ),
    }
}

/// One line on what a building is for.
pub fn blurb(building: Building) -> String {
    match building {
        Building::Field => tr!("widgets.blurb.grows_crops_province_s_farmland"),
        Building::Canal => tr!("widgets.blurb.joins_waters"),
        Building::Pasture => tr!("widgets.blurb.raises_herds_grazing_land"),
        Building::Fishery => tr!("widgets.blurb.fishes_coast_needs_coastline"),
        Building::HuntingPost => {
            tr!("widgets.blurb.takes_wild_game_hunt_harder")
        }
        Building::LumberCamp => {
            tr!("widgets.blurb.fells_wood_from_standing_forest")
        }
        Building::SurfaceMine => tr!("widgets.blurb.digs_ore_from_surface"),
        Building::Mineshaft => tr!("widgets.blurb.follows_ore_underground"),
        Building::BoreWell => tr!("widgets.blurb.pumps_brine_other_liquids_up"),
        Building::OilWell => tr!("widgets.blurb.drills_petroleum_gas"),
        Building::Quarry => tr!("widgets.blurb.cuts_bulk_stone"),
        Building::OilPress => tr!("widgets.blurb.presses_crops_into_oil_limited"),
        Building::TextileMill => tr!("widgets.blurb.weaves_yarn_into_cloth_limited_supply"),
        Building::SpinningMill => tr!("widgets.blurb.spins_fibre_into_yarn_thread_or"),
        Building::FlourMill => tr!("widgets.blurb.grinds_grain_flour_limited_supply"),
        Building::FoodWorks => tr!("widgets.blurb.turns_crops_into_sugar"),
        Building::Cannery => tr!("widgets.blurb.seals_food_in_cans"),
        Building::Creamery => tr!("widgets.blurb.churns_milk_into_butter"),
        Building::FactoryCreamery => tr!("widgets.blurb.makes_dairy_on_factory_scale"),
        Building::Apiary => tr!("widgets.blurb.keeps_bees_for_honey_and_wax"),
        Building::CandleMaker => tr!("widgets.blurb.makes_candles_from_wax"),
        Building::Refinery => tr!("widgets.blurb.refines_crude_oil"),
        Building::Bakery => tr!("widgets.blurb.bakes_bread_province_small_ovens"),
        Building::IndustrialBakery => tr!("widgets.blurb.bakes_bread_whole_country_factory_ovens"),
        Building::LeavenWorks => tr!("widgets.blurb.keeps_yeast_and_starter"),
        Building::Sawmill => tr!("widgets.blurb.saws_logs_into_lumber"),
        Building::IndustrialMill => tr!("widgets.blurb.heavy_industry_on_great_scale"),
        Building::Kiln => tr!("widgets.blurb.fires_earth_into_glass"),
        Building::PartsWorks => tr!("widgets.blurb.makes_vehicle_parts"),
        Building::VehiclePlant => tr!("widgets.blurb.assembles_vehicles"),
        Building::FreightDepot => tr!("widgets.blurb.hauls_goods"),
        Building::Housing => tr!("widgets.blurb.homes_for_the_province"),
        Building::PublicWorks => tr!("widgets.blurb.adds_construction_labour_whole_state"),
        Building::School => tr!("widgets.blurb.teaches_people_next_level_up"),
        Building::Smelter => tr!("widgets.blurb.turns_ore_into_metal_burning"),
        Building::DryDock => tr!("widgets.blurb.builds_ships_wooden_or_metal"),
        Building::Port => tr!("widgets.blurb.quay_coast_ships_come_trade"),
        Building::FossilPowerPlant => tr!("widgets.blurb.burns_coal_oil_gas_or"),
        Building::RenewablePowerPlant => tr!("widgets.blurb.makes_electricity_from_water_sun"),
        Building::NuclearPowerPlant => tr!("widgets.blurb.splits_atoms_great_deal_power"),
        Building::Substation => tr!("widgets.blurb.joins_this_province_its_neighbours"),
        Building::Pipeline => tr!("widgets.blurb.pipes_liquids"),
    }
}

/// The colour a meter takes as it fills: calm, then a warning, then red.
pub fn fill_color(fraction: f32) -> Color32 {
    if fraction >= 1.0 {
        theme::danger()
    } else if fraction >= 0.85 {
        theme::warn()
    } else {
        theme::accent()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_building_has_a_category_and_a_line_about_it() {
        for building in Building::ALL {
            assert!(!category(building).0.is_empty());
            assert!(blurb(building).len() > 10, "{building:?}");
        }
    }

    #[test]
    fn meters_warn_before_they_are_full() {
        assert_eq!(fill_color(0.2), theme::accent());
        assert_eq!(fill_color(0.9), theme::warn());
        assert_eq!(fill_color(1.0), theme::danger());
    }
}
