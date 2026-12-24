//! The canals on the map: each cut along its true way once the player is close enough, its locks closer still, and
//! its name beside it.

use crate::session::{CanalMark, GameSession};
use crate::ui::{canal_art, theme};

/// The view's half height, in degrees, below which the canals are drawn, named, and shown with their locks.
const CANALS_FROM: f32 = 28.0;
const NAMES_FROM: f32 = 14.0;
const LOCKS_FROM: f32 = 3.5;

/// The width of a ship canal's water, in degrees (wider than life, to be seen), and the least and most it takes on
/// screen, in points. A barge canal is narrower.
const WATER_DEGREES: f32 = 0.0055;
const WATER_POINTS: [f32; 2] = [2.2, 11.0];
const BARGE: f32 = 0.7;

/// The length of one lock chamber, in degrees, and the least and most it takes on screen, in points.
const CHAMBER_DEGREES: f32 = 0.009;
const CHAMBER_POINTS: [f32; 2] = [5.0, 30.0];

/// Draws them on the background layer, under every panel.
pub fn draw(ctx: &egui::Context, session: &GameSession, free: egui::Rect) {
    let camera = &session.camera;
    if camera.half_height() > CANALS_FROM {
        return;
    }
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
    for (mark, path) in &marks {
        let banks = canal_art::Banks::from_key(&mark.banks);
        canal_art::channel(&painter, path, &mark.legs, banks, width(mark));
    }
    if camera.half_height() <= LOCKS_FROM {
        let length = (per_degree * CHAMBER_DEGREES).clamp(CHAMBER_POINTS[0], CHAMBER_POINTS[1]);
        for (mark, path) in &marks {
            for lock in &mark.locks {
                let foot = at(lock.at);
                if let Some(along) = heading(path, foot) {
                    canal_art::lock(&painter, foot, along, lock.chambers, length, width(mark));
                }
            }
        }
    }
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
        let place = middle + side * (width(mark) * 3.0 + 6.0);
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

/// Which way the path runs where it passes nearest `point`, one unit long.
fn heading(path: &[egui::Pos2], point: egui::Pos2) -> Option<egui::Vec2> {
    let away = |pair: &[egui::Pos2]| {
        let leg = pair[1] - pair[0];
        let t = ((point - pair[0]).dot(leg) / leg.length_sq().max(1e-6)).clamp(0.0, 1.0);
        point.distance(pair[0] + leg * t)
    };
    path.windows(2)
        .filter(|pair| pair[0] != pair[1])
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .map(|pair| (pair[1] - pair[0]).normalized())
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
    fn names_and_locks_follow_the_way_the_canal_runs() {
        let path = [
            egui::pos2(0.0, 0.0),
            egui::pos2(10.0, 0.0),
            egui::pos2(10.0, 30.0),
        ];
        let (foot, along) = half_way(&path).unwrap();
        assert_eq!(foot, egui::pos2(10.0, 10.0));
        assert_eq!(along, egui::vec2(0.0, 1.0));
        assert_eq!(half_way(&path[..1]), None);
        assert_eq!(
            heading(&path, egui::pos2(3.0, 1.0)),
            Some(egui::vec2(1.0, 0.0))
        );
        assert_eq!(
            heading(&path, egui::pos2(12.0, 25.0)),
            Some(egui::vec2(0.0, 1.0))
        );
    }
}
