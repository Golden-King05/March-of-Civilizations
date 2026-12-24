//! The canals as part of the map: plain water, the colour of the lakes, running where the canal really runs.
//!
//! Nothing is drawn along the canal but the water, so that it reads as geography and joins its lakes and seas without
//! a seam. Where the way runs through open water nothing is drawn: the lake or the sea is the way. From far out,
//! where the map's rivers have faded, the whole way is drawn so that it does not break up.

use egui::{Color32, Pos2, Shape, Stroke};
use moc_core::canal::Leg;

use crate::ui::theme;

/// The colour of the lakes on the map.
fn water() -> Color32 {
    let [r, g, b] = moc_render::WaterStyle::default().fresh.0;
    theme::adapt(Color32::from_rgb(r, g, b))
}

/// Draws one canal along `path`, whose legs are `legs`, with water `width` points across. With `whole`, the open
/// water legs are drawn too.
pub fn channel(painter: &egui::Painter, path: &[Pos2], legs: &[Leg], width: f32, whole: bool) {
    // Each unbroken stretch to be drawn is one line.
    let mut runs: Vec<Vec<Pos2>> = Vec::new();
    let mut running = false;
    for (pair, &leg) in path.windows(2).zip(legs) {
        if leg == Leg::Open && !whole {
            running = false;
            continue;
        }
        match runs.last_mut() {
            Some(points) if running => points.push(pair[1]),
            _ => runs.push(pair.to_vec()),
        }
        running = true;
    }
    for points in runs {
        painter.add(Shape::line(points, Stroke::new(width, water())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canal_is_drawn_only_where_it_leaves_open_water() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let path: Vec<Pos2> = (0..5).map(|i| egui::pos2(i as f32 * 40.0, 100.0)).collect();
        let lines = |legs: &[Leg], whole: bool| {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                channel(ui.painter(), &path, legs, 8.0, whole);
            });
            out.shapes
                .iter()
                .filter(|clipped| matches!(clipped.shape, Shape::Path(_)))
                .count()
        };
        assert_eq!(lines(&[Leg::Dug, Leg::Cut, Leg::Pool, Leg::Dug], false), 1);
        assert_eq!(lines(&[Leg::Dug, Leg::Open, Leg::Open, Leg::Cut], false), 2);
        assert_eq!(lines(&[Leg::Open; 4], false), 0);
        assert_eq!(lines(&[Leg::Dug, Leg::Open, Leg::Open, Leg::Cut], true), 1);
    }
}
