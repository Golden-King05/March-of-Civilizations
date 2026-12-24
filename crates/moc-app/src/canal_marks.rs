//! The canals on the map: each runs as water along its true way at every zoom, with its name beside it once the
//! player is close enough. One being dug is water where it is dug and a broken line where it is not, and the way
//! being picked for a new one is a bold broken line.

use crate::session::{CanalMark, GameSession};
use crate::ui::{canal_art, theme};

/// The view's half height, in degrees, below which the canals are named.
const NAMES_FROM: f32 = 14.0;
/// Above this half height the rivers fade from the map, so a canal draws its whole way itself, open water and all.
const WHOLE_FROM: f32 = 20.0;

/// The width of a ship canal's water, in degrees (wider than life, to be seen), and the least and most it takes on
/// screen, in points. A barge canal is narrower.
const WATER_DEGREES: f32 = 0.004;
const WATER_POINTS: [f32; 2] = [1.6, 6.0];
const BARGE: f32 = 0.7;

/// Draws them on the background layer, under every panel.
pub fn draw(ctx: &egui::Context, session: &GameSession, free: egui::Rect) {
    let camera = &session.camera;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new("canals"),
    ));
    let painter = painter.with_clip_rect(free);
    let points_per_pixel = 1.0 / ctx.pixels_per_point();
    let at = |point: [f32; 2]| {
        let pixel = camera.world_to_screen(glam::Vec2::new(point[0], point[1]));
        egui::pos2(pixel.x * points_per_pixel, pixel.y * points_per_pixel)
    };
    let per_degree = (at([0.0, 1.0]) - at([0.0, 0.0])).length();
    let screen = ctx.content_rect().expand(40.0);
    let width = |mark: &CanalMark| {
        let ship = (per_degree * WATER_DEGREES).clamp(WATER_POINTS[0], WATER_POINTS[1]);
        if mark.narrow { ship * BARGE } else { ship }
    };

    let marks: Vec<(CanalMark, Vec<egui::Pos2>)> = session
        .canal_marks()
        .into_iter()
        .map(|mark| {
            let path: Vec<egui::Pos2> = mark.route.iter().map(|&point| at(point)).collect();
            (mark, path)
        })
        .filter(|(_, path)| screen.intersects(egui::Rect::from_points(path)))
        .collect();
    let whole = camera.half_height() > WHOLE_FROM;
    for (mark, path) in &marks {
        canal_art::channel(&painter, path, &mark.legs, width(mark), whole);
    }
    let ship = (per_degree * WATER_DEGREES).clamp(WATER_POINTS[0], WATER_POINTS[1]);
    for works in session.canal_works() {
        let path: Vec<egui::Pos2> = works.points.iter().map(|&point| at(point)).collect();
        dig_marks(&painter, &path, &works.dug, ship);
    }
    let picked: Vec<egui::Pos2> = session
        .picked_way()
        .iter()
        .map(|&point| at(point))
        .collect();
    picked_marks(&painter, &picked);
    if camera.half_height() > NAMES_FROM {
        return;
    }
    // Names last, lettered on the map itself beside the canal, with a rim to read against. One that would cover
    // another is left out.
    let mut taken: Vec<egui::Rect> = Vec::new();
    for (mark, path) in &marks {
        let Some((middle, along)) = half_way(path) else {
            continue;
        };
        // To the side of the canal that is farther right, so the name runs away from it.
        let mut side = egui::vec2(-along.y, along.x);
        if side.x < 0.0 {
            side = -side;
        }
        let place = middle + side * (width(mark) + 8.0);
        let size = egui::vec2(mark.name.chars().count() as f32 * 6.8, 16.0);
        let room = egui::Rect::from_min_size(place - egui::vec2(0.0, size.y / 2.0), size);
        if taken.iter().any(|other| other.intersects(room)) {
            continue;
        }
        taken.push(room);
        let letter = |offset: egui::Vec2, color: egui::Color32| {
            painter.text(
                place + offset,
                egui::Align2::LEFT_CENTER,
                &mark.name,
                theme::strong(12.0),
                color,
            );
        };
        for x in [-1.0, 0.0, 1.0] {
            for y in [-1.0, 0.0, 1.0] {
                letter(egui::vec2(x, y) * 1.3, theme::panel());
            }
        }
        letter(egui::Vec2::ZERO, theme::text());
    }
}

/// The point half way along a path on screen, and which way the path runs there, one unit long.
fn half_way(path: &[egui::Pos2]) -> Option<(egui::Pos2, egui::Vec2)> {
    let total: f32 = path.windows(2).map(|p| p[0].distance(p[1])).sum();
    let mut left = total / 2.0;
    for pair in path.windows(2) {
        let step = pair[0].distance(pair[1]);
        if left <= step && step > 0.0 {
            let along = (pair[1] - pair[0]) / step;
            return Some((pair[0] + along * left, along));
        }
        left -= step;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_way_the_canal_runs() {
        let path = [
            egui::pos2(0.0, 0.0),
            egui::pos2(10.0, 0.0),
            egui::pos2(10.0, 30.0),
        ];
        let (foot, along) = half_way(&path).unwrap();
        assert_eq!(foot, egui::pos2(10.0, 10.0));
        assert_eq!(along, egui::vec2(0.0, 1.0));
        assert_eq!(half_way(&path[..1]), None);
    }
}

/// A canal being dug: water between two dug provinces and a broken line elsewhere, with a disc on each province that
/// is dug and a ring on each that is not, so the difference is not only one of colour.
fn dig_marks(painter: &egui::Painter, path: &[egui::Pos2], dug: &[f32], width: f32) {
    let done = |index: usize| dug.get(index).is_some_and(|&dug| dug >= 1.0);
    for (index, pair) in path.windows(2).enumerate() {
        if done(index) && done(index + 1) {
            painter.line_segment(
                [pair[0], pair[1]],
                egui::Stroke::new(width, theme::map_water()),
            );
        } else {
            let casing = egui::Stroke::new(4.5, egui::Color32::from_black_alpha(170));
            painter.extend(egui::Shape::dashed_line(pair, casing, 7.0, 5.0));
            painter.extend(egui::Shape::dashed_line(
                pair,
                egui::Stroke::new(2.0, theme::warn()),
                7.0,
                5.0,
            ));
        }
    }
    for (index, &point) in path.iter().enumerate() {
        painter.circle_filled(point, 4.5, egui::Color32::from_black_alpha(170));
        if done(index) {
            painter.circle_filled(point, 3.0, theme::map_water());
        } else {
            painter.circle_stroke(point, 3.0, egui::Stroke::new(1.5, theme::warn()));
        }
    }
}

/// The way being picked: a bold broken line with a disc on each province, the first and last larger.
fn picked_marks(painter: &egui::Painter, path: &[egui::Pos2]) {
    let casing = egui::Stroke::new(7.0, egui::Color32::from_black_alpha(190));
    let stroke = egui::Stroke::new(3.5, theme::accent_hi());
    for pair in path.windows(2) {
        painter.extend(egui::Shape::dashed_line(pair, casing, 11.0, 6.0));
        painter.extend(egui::Shape::dashed_line(pair, stroke, 11.0, 6.0));
    }
    for (index, &point) in path.iter().enumerate() {
        let end = index == 0 || index + 1 == path.len();
        let radius = if end { 6.5 } else { 3.5 };
        painter.circle_filled(point, radius + 2.0, egui::Color32::from_black_alpha(190));
        painter.circle_filled(point, radius, theme::accent_hi());
    }
}
