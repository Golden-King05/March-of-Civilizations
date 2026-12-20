//! Small drawing helpers shared by the panels: sections, meters, bars, chips.
//!
//! Everything here is drawn from shapes rather than glyphs. The bundled fonts have no
//! icon characters, and one that is missing shows as an empty box, so a dot is a
//! circle and a bar is a rectangle.

use egui::{Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Ui, vec2};
use moc_core::Building;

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
            ui.label(RichText::new(text).font(theme::strong(11.5)).color(ink));
        });
}

/// What kind of thing a building is, and the colour that stands for it.
pub fn category(building: Building) -> (&'static str, Color32) {
    match building {
        Building::Field
        | Building::Pasture
        | Building::Fishery
        | Building::HuntingPost
        | Building::LumberCamp => ("Land", theme::adapt(Color32::from_rgb(120, 164, 98))),
        Building::SurfaceMine
        | Building::Mineshaft
        | Building::BoreWell
        | Building::OilWell
        | Building::Quarry => ("Ground", theme::adapt(Color32::from_rgb(184, 146, 104))),
        Building::OilPress | Building::Smelter | Building::DryDock | Building::PublicWorks => {
            ("Industry", theme::adapt(Color32::from_rgb(208, 128, 72)))
        }
        Building::FossilPowerPlant
        | Building::RenewablePowerPlant
        | Building::NuclearPowerPlant
        | Building::Substation => ("Power", theme::adapt(Color32::from_rgb(226, 198, 84))),
        Building::Port => ("Trade", theme::adapt(Color32::from_rgb(92, 150, 196))),
        Building::School => ("Learning", theme::adapt(Color32::from_rgb(156, 124, 204))),
    }
}

/// One line on what a building is for.
pub fn blurb(building: Building) -> &'static str {
    match building {
        Building::Field => "Grows crops on the province's farmland.",
        Building::Pasture => "Raises herds on grazing land.",
        Building::Fishery => "Fishes the coast. Needs a coastline.",
        Building::HuntingPost => {
            "Takes wild game. Hunt harder than the herd breeds and it is gone."
        }
        Building::LumberCamp => {
            "Fells wood from standing forest. Cut harder than it regrows and it is gone."
        }
        Building::SurfaceMine => "Digs ore from the surface.",
        Building::Mineshaft => "Follows ore underground.",
        Building::BoreWell => "Pumps brine and other liquids up from shallow wells.",
        Building::OilWell => "Drills for petroleum and gas.",
        Building::Quarry => "Cuts bulk stone.",
        Building::OilPress => "Presses crops into oil. Limited by supply, not by land.",
        Building::PublicWorks => "Adds construction labour to the whole state.",
        Building::School => "Teaches people the next level up.",
        Building::Smelter => "Turns ore into metal, burning fuel to do it.",
        Building::DryDock => "Builds ships, wooden or metal, for fishing, trade and the very rich.",
        Building::Port => "A quay on the coast: ships come in, trade capacity goes out.",
        Building::FossilPowerPlant => "Burns coal, oil, gas or wood to make electricity.",
        Building::RenewablePowerPlant => "Makes electricity from water, sun, wind or heat.",
        Building::NuclearPowerPlant => "Splits atoms for a great deal of power.",
        Building::Substation => "Joins this province to its neighbours in a power grid.",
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
