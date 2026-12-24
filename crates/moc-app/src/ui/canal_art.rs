//! The canals as part of the map: a channel cut into the ground between low banks, lit from the north-west like the
//! relief around it, with the chief locks standing where they are.
//!
//! The water is the map's own, so that a canal joins its lakes and seas without a seam, and where the way runs
//! through open water there is only a faint line of the dredged channel.

use egui::{Color32, Pos2, Shape, Stroke, Vec2, vec2};
use moc_core::canal::Leg;

use crate::ui::theme;

/// The ground a canal is cut through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Banks {
    Desert,
    Forest,
    Fields,
    Rock,
}

impl Banks {
    /// What `canals.csv` names; an unknown name is farmland.
    pub fn from_key(key: &str) -> Self {
        match key {
            "desert" => Banks::Desert,
            "forest" => Banks::Forest,
            "rock" => Banks::Rock,
            _ => Banks::Fields,
        }
    }

    fn color(self) -> Color32 {
        match self {
            Banks::Desert => Color32::from_rgb(170, 154, 122),
            Banks::Forest => Color32::from_rgb(98, 112, 88),
            Banks::Fields => Color32::from_rgb(126, 128, 104),
            Banks::Rock => Color32::from_rgb(134, 118, 102),
        }
    }

    /// The width of one bank, against the width of the water.
    fn spread(self) -> f32 {
        match self {
            Banks::Desert => 0.65,
            Banks::Forest => 0.6,
            Banks::Fields => 0.45,
            Banks::Rock => 0.85,
        }
    }
}

const CONCRETE: Color32 = Color32::from_rgb(178, 176, 168);
const CONCRETE_FACE: Color32 = Color32::from_rgb(112, 110, 104);
const GATE: Color32 = Color32::from_rgb(52, 54, 58);

/// The colour of the lakes on the map.
fn water() -> Color32 {
    let [r, g, b] = moc_render::WaterStyle::default().fresh.0;
    theme::adapt(Color32::from_rgb(r, g, b))
}

/// Draws one canal along `path`, whose legs are `legs`, with water `width` points across.
pub fn channel(painter: &egui::Painter, path: &[Pos2], legs: &[Leg], banks: Banks, width: f32) {
    // The way in runs of one kind of leg, each drawn as one line.
    let mut runs: Vec<(Leg, Vec<Pos2>)> = Vec::new();
    for (pair, &leg) in path.windows(2).zip(legs) {
        match runs.last_mut() {
            Some((kind, points)) if *kind == leg => points.push(pair[1]),
            _ => runs.push((leg, pair.to_vec())),
        }
    }
    let line = |points: &[Pos2], shift: Vec2, across: f32, color: Color32| {
        let points = points.iter().map(|&p| p + shift).collect();
        painter.add(Shape::line(points, Stroke::new(across, color)));
    };
    let bank = |leg: Leg| match leg {
        Leg::Cut => width * banks.spread() * 1.8,
        _ => width * banks.spread(),
    };
    // The small lakes the way widens into: an oval laid along the leg.
    let pools: Vec<(Pos2, Vec2, f32)> = path
        .windows(2)
        .zip(legs)
        .filter(|(pair, leg)| **leg == Leg::Pool && pair[0] != pair[1])
        .map(|(pair, _)| {
            let leg = pair[1] - pair[0];
            let reach = (leg.length() * 0.55).max(width * 1.4);
            (pair[0] + leg * 0.5, leg.normalized(), reach)
        })
        .collect();
    let oval = |centre: Pos2, along: Vec2, reach: f32, across: f32, color: Color32| {
        let side = vec2(-along.y, along.x);
        let points = (0..28)
            .map(|i| {
                let turn = i as f32 / 28.0 * std::f32::consts::TAU;
                centre + along * (turn.cos() * reach) + side * (turn.sin() * across)
            })
            .collect();
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let ground = theme::adapt(banks.color());
    let [r, g, b, _] = ground.to_array();
    let deep = Color32::from_rgb(
        (f32::from(r) * 0.7) as u8,
        (f32::from(g) * 0.7) as u8,
        (f32::from(b) * 0.7) as u8,
    );
    let dug = |run: &&(Leg, Vec<Pos2>)| run.0 != Leg::Open;

    // Every bank before any water, so that one run does not cross out the next.
    for (leg, points) in runs.iter().filter(dug) {
        let across = width + 2.0 * bank(*leg);
        let fall = vec2(1.0, 1.0) * bank(*leg) * 0.45;
        line(points, fall, across, Color32::from_black_alpha(45));
        line(points, Vec2::ZERO, across, ground);
        // The lit crest on the north-west side.
        line(
            points,
            -vec2(1.0, 1.0) * bank(*leg) * 0.3,
            across - bank(*leg),
            Color32::from_white_alpha(38),
        );
        if *leg == Leg::Cut {
            // The stepped wall of a deep cutting.
            line(points, Vec2::ZERO, width + bank(*leg), deep);
        }
    }
    for &(centre, along, reach) in &pools {
        let rim = width * banks.spread() * 0.6;
        oval(centre, along, reach + rim, width * 1.5 + rim, ground);
    }
    for (leg, points) in &runs {
        if *leg == Leg::Open {
            let [r, g, b] = moc_render::WaterStyle::default().river.0;
            let color = theme::adapt(Color32::from_rgb(r, g, b));
            line(points, Vec2::ZERO, (width * 0.45).max(1.0), color);
            continue;
        }
        let across = width;
        line(points, Vec2::ZERO, across, water());
        if across >= 4.0 {
            // The bank's shadow on the water: the channel lies below the ground.
            line(
                points,
                -vec2(1.0, 1.0) * across * 0.22,
                across * 0.3,
                Color32::from_black_alpha(75),
            );
        }
    }
    for &(centre, along, reach) in &pools {
        oval(centre, along, reach, width * 1.5, water());
    }
}

/// Draws the locks at `at`, lying along `along` (one unit long): `chambers` steps each `length` points long, on a
/// canal `width` points across. The ship climbs toward `along`.
pub fn lock(
    painter: &egui::Painter,
    at: Pos2,
    along: Vec2,
    chambers: u32,
    length: f32,
    width: f32,
) {
    let across = vec2(-along.y, along.x);
    let total = length * chambers as f32;
    let start = at - along * (total / 2.0);
    let quad = |from: f32, to: f32, left: f32, right: f32, shift: Vec2, color: Color32| {
        let corner = |x: f32, z: f32| start + along * x + across * z + shift;
        painter.add(Shape::convex_polygon(
            vec![
                corner(from, left),
                corner(to, left),
                corner(to, right),
                corner(from, right),
            ],
            color,
            Stroke::NONE,
        ));
    };
    let half = width * 0.75;
    let wall = (width * 0.45).max(1.4);
    let height = (width * 0.55).max(1.4);
    let lift = vec2(-0.3, -1.0) * height;

    // The water, a shade lighter at each step up.
    let [r, g, b, _] = water().to_array();
    for step in 0..chambers {
        let raise = (step * 9).min(60) as u8;
        let color = Color32::from_rgb(
            r.saturating_add(raise),
            g.saturating_add(raise),
            b.saturating_add(raise),
        );
        let from = step as f32 * length;
        quad(from, from + length, -half, half, Vec2::ZERO, color);
    }
    // The walls, standing a little above the ground: shadow, face, top.
    for side in [-1.0, 1.0] {
        let (near, far) = (side * half, side * (half + wall));
        let fall = vec2(1.0, 0.8) * height;
        quad(0.0, total, near, far, fall, Color32::from_black_alpha(60));
        quad(
            0.0,
            total,
            near,
            far,
            Vec2::ZERO,
            theme::adapt(CONCRETE_FACE),
        );
        quad(
            0.0,
            total,
            near,
            far,
            lift * 0.5,
            theme::adapt(CONCRETE_FACE),
        );
        quad(0.0, total, near, far, lift, theme::adapt(CONCRETE));
    }
    // A pair of mitre gates at the end of every step, their point toward the higher water.
    let gate = Stroke::new((width * 0.16).max(1.0), theme::adapt(GATE));
    for step in 0..=chambers {
        let foot = start + along * (step as f32 * length) + lift * 0.5;
        let point = foot + along * half.min(length * 0.35);
        for side in [-1.0, 1.0] {
            painter.line_segment([foot + across * (side * half), point], gate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canal_draws_every_kind_of_leg_and_its_locks() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let path: Vec<Pos2> = (0..5).map(|i| egui::pos2(i as f32 * 40.0, 100.0)).collect();
        let legs = [Leg::Dug, Leg::Open, Leg::Cut, Leg::Pool];
        for name in ["desert", "forest", "fields", "rock"] {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                channel(ui.painter(), &path, &legs, Banks::from_key(name), 8.0);
                lock(
                    ui.painter(),
                    egui::pos2(80.0, 100.0),
                    vec2(1.0, 0.0),
                    3,
                    20.0,
                    8.0,
                );
            });
            assert!(out.shapes.len() > 30, "{name}: {}", out.shapes.len());
        }
        assert_eq!(Banks::from_key("rock"), Banks::Rock);
        assert_eq!(Banks::from_key("something else"), Banks::Fields);
    }
}
