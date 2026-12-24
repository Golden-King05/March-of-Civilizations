//! The pipelines drawn over the map, from the centre of each province on a line's way to the next.
//!
//! Which pipeline it is shows in the stroke as well as the colour: crude is a solid line, gas dashed and fuel
//! dotted. A line that carries nothing yet, or any more, is faint and thin.

use crate::session::GameSession;
use crate::ui::theme;

/// Draws them on the background layer, under every panel.
pub fn draw(ctx: &egui::Context, session: &GameSession, free: egui::Rect) {
    let routes = session.pipeline_routes();
    if routes.is_empty() {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new("pipeline lines"),
    ));
    let painter = painter.with_clip_rect(free);
    let camera = &session.camera;
    let points_per_pixel = 1.0 / ctx.pixels_per_point();
    let at = |point: [f32; 2]| {
        let pixel = camera.world_to_screen(glam::Vec2::new(point[0], point[1]));
        egui::pos2(pixel.x * points_per_pixel, pixel.y * points_per_pixel)
    };
    for route in routes {
        let color = match route.style {
            0 => theme::warn(),
            1 => theme::good(),
            _ => theme::danger(),
        };
        let (width, fade) = if route.works { (4.0, 1.0) } else { (2.0, 0.65) };
        let color = color.gamma_multiply(fade);
        let casing = egui::Stroke::new(width + 3.0, egui::Color32::from_black_alpha(190));
        let stroke = egui::Stroke::new(width, color);
        // Each run is drawn as one path, so that dashes and dots carry on from province to province. A step across
        // the edge of the world ends a run: it would otherwise be drawn the long way round.
        for run in route.points.chunk_by(|a, b| (a[0] - b[0]).abs() <= 180.0) {
            let path: Vec<egui::Pos2> = run.iter().map(|&point| at(point)).collect();
            painter.add(egui::Shape::line(path.clone(), casing));
            match route.style {
                0 => {
                    painter.add(egui::Shape::line(path, stroke));
                }
                1 => painter.extend(egui::Shape::dashed_line(&path, stroke, 9.0, 6.0)),
                _ => painter.extend(egui::Shape::dotted_line(&path, color, 8.0, width * 0.75)),
            }
        }
        for end in [route.points.first(), route.points.last()]
            .into_iter()
            .flatten()
        {
            painter.circle_filled(at(*end), width + 2.0, egui::Color32::from_black_alpha(190));
            painter.circle_filled(at(*end), width, color);
        }
    }
}
