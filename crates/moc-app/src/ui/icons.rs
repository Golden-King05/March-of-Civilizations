//! The game's icons, drawn with the painter so they take the colour of the theme and are sharp at any size.
//!
//! Each icon is a handful of strokes in a unit square, scaled to the rectangle it is given. They are deliberately simple
//! line pictures: a gear for production, a ship for trade, a flask for technology.
#![allow(dead_code)] // adopted screen by screen as the interface is rebuilt

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Menu,
    Close,
    Play,
    Pause,
    Country,
    Economy,
    Production,
    Building,
    Trade,
    Diplomacy,
    Tech,
    Population,
    Budget,
    Terrain,
    Search,
    ChevronRight,
    ChevronDown,
    Check,
    Warning,
    Globe,
    Star,
    Settings,
    /// A framed picture.
    Gallery,
    ChevronLeft,
}

/// Draws an icon filling `rect` (a square reads best) in `color`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let origin = rect.center() - egui::vec2(size, size) * 0.5;
    let at = |x: f32, y: f32| -> Pos2 { pos2(origin.x + x * size, origin.y + y * size) };
    let width = (size * 0.085).max(1.3);
    let stroke = Stroke::new(width, color);
    let soft = color.gamma_multiply(0.28);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|(x, y)| at(*x, *y)).collect(),
            stroke,
        ));
    };
    let closed = |points: &[(f32, f32)], fill: Color32| {
        painter.add(Shape::convex_polygon(
            points.iter().map(|(x, y)| at(*x, *y)).collect(),
            fill,
            stroke,
        ));
    };
    let circle = |x: f32, y: f32, r: f32, fill: Color32| {
        painter.circle(at(x, y), r * size, fill, stroke);
    };
    match icon {
        Icon::Menu => {
            for y in [0.27, 0.5, 0.73] {
                line(&[(0.18, y), (0.82, y)]);
            }
        }
        Icon::Close => {
            line(&[(0.24, 0.24), (0.76, 0.76)]);
            line(&[(0.76, 0.24), (0.24, 0.76)]);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![at(0.28, 0.18), at(0.8, 0.5), at(0.28, 0.82)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for x in [0.26, 0.58] {
                painter.rect_filled(
                    Rect::from_min_max(at(x, 0.2), at(x + 0.16, 0.8)),
                    egui::CornerRadius::same(1),
                    color,
                );
            }
        }
        Icon::Country => {
            // A flag on a pole.
            line(&[(0.24, 0.86), (0.24, 0.14)]);
            closed(
                &[
                    (0.24, 0.16),
                    (0.82, 0.16),
                    (0.68, 0.36),
                    (0.82, 0.56),
                    (0.24, 0.56),
                ],
                soft,
            );
        }
        Icon::Economy => {
            // Rising bars on a baseline.
            line(&[(0.14, 0.84), (0.86, 0.84)]);
            for (x, top) in [(0.2, 0.56), (0.42, 0.4), (0.64, 0.2)] {
                painter.rect(
                    Rect::from_min_max(at(x, top), at(x + 0.16, 0.84)),
                    egui::CornerRadius::same(1),
                    soft,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        Icon::Production => {
            // A gear: a ring with eight teeth.
            let centre = at(0.5, 0.5);
            for tooth in 0..8 {
                let angle = tooth as f32 * std::f32::consts::TAU / 8.0;
                let direction = egui::vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [
                        centre + direction * size * 0.31,
                        centre + direction * size * 0.44,
                    ],
                    Stroke::new(width * 1.5, color),
                );
            }
            circle(0.5, 0.5, 0.29, Color32::TRANSPARENT);
            circle(0.5, 0.5, 0.1, Color32::TRANSPARENT);
        }
        Icon::Building => {
            // A mill: sawtooth roof, a chimney, a door.
            closed(
                &[
                    (0.14, 0.84),
                    (0.14, 0.4),
                    (0.38, 0.54),
                    (0.38, 0.4),
                    (0.62, 0.54),
                    (0.62, 0.3),
                    (0.86, 0.3),
                    (0.86, 0.84),
                ],
                soft,
            );
            line(&[(0.7, 0.3), (0.7, 0.14)]);
            line(&[(0.44, 0.84), (0.44, 0.68), (0.56, 0.68), (0.56, 0.84)]);
        }
        Icon::Trade => {
            // A ship: hull, mast and sail.
            closed(&[(0.12, 0.6), (0.88, 0.6), (0.72, 0.8), (0.28, 0.8)], soft);
            line(&[(0.5, 0.6), (0.5, 0.16)]);
            closed(
                &[(0.54, 0.2), (0.54, 0.54), (0.8, 0.54)],
                Color32::TRANSPARENT,
            );
            line(&[(0.46, 0.3), (0.46, 0.54), (0.24, 0.54)]);
        }
        Icon::Diplomacy => {
            // A scroll with a seal.
            closed(
                &[(0.24, 0.14), (0.76, 0.14), (0.76, 0.86), (0.24, 0.86)],
                soft,
            );
            line(&[(0.36, 0.32), (0.64, 0.32)]);
            line(&[(0.36, 0.46), (0.64, 0.46)]);
            circle(0.5, 0.68, 0.08, color);
        }
        Icon::Tech => {
            // A flask.
            line(&[
                (0.4, 0.14),
                (0.4, 0.4),
                (0.18, 0.8),
                (0.82, 0.8),
                (0.6, 0.4),
                (0.6, 0.14),
            ]);
            line(&[(0.34, 0.14), (0.66, 0.14)]);
            line(&[(0.3, 0.62), (0.7, 0.62)]);
        }
        Icon::Population => {
            circle(0.5, 0.32, 0.14, soft);
            painter.add(Shape::line(
                (0..=12)
                    .map(|i| {
                        let t = std::f32::consts::PI * i as f32 / 12.0;
                        at(0.5 - 0.32 * t.cos(), 0.86 - 0.3 * t.sin())
                    })
                    .collect(),
                stroke,
            ));
        }
        Icon::Budget => {
            // A coin.
            circle(0.5, 0.5, 0.36, soft);
            circle(0.5, 0.5, 0.22, Color32::TRANSPARENT);
        }
        Icon::Terrain => {
            closed(&[(0.1, 0.8), (0.4, 0.28), (0.62, 0.8)], soft);
            closed(&[(0.46, 0.8), (0.68, 0.46), (0.9, 0.8)], soft);
        }
        Icon::Search => {
            circle(0.44, 0.44, 0.24, Color32::TRANSPARENT);
            line(&[(0.62, 0.62), (0.84, 0.84)]);
        }
        Icon::ChevronRight => line(&[(0.38, 0.22), (0.64, 0.5), (0.38, 0.78)]),
        Icon::ChevronDown => line(&[(0.22, 0.38), (0.5, 0.64), (0.78, 0.38)]),
        Icon::Check => line(&[(0.2, 0.52), (0.42, 0.74), (0.8, 0.28)]),
        Icon::Warning => {
            closed(&[(0.5, 0.14), (0.9, 0.82), (0.1, 0.82)], soft);
            line(&[(0.5, 0.4), (0.5, 0.6)]);
            painter.circle_filled(at(0.5, 0.72), size * 0.04, color);
        }
        Icon::Globe => {
            circle(0.5, 0.5, 0.38, Color32::TRANSPARENT);
            line(&[(0.12, 0.5), (0.88, 0.5)]);
            painter.add(Shape::closed_line(
                (0..24)
                    .map(|i| {
                        let t = std::f32::consts::TAU * i as f32 / 24.0;
                        at(0.5 + 0.17 * t.cos(), 0.5 + 0.38 * t.sin())
                    })
                    .collect(),
                stroke,
            ));
        }
        Icon::Star => {
            let points: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / 10.0;
                    let radius = if i % 2 == 0 { 0.4 } else { 0.18 };
                    (0.5 + radius * angle.cos(), 0.52 + radius * angle.sin())
                })
                .collect();
            closed(&points, soft);
        }
        Icon::Gallery => {
            // A picture in a frame: a hill and a sun.
            painter.rect(
                Rect::from_min_max(at(0.12, 0.2), at(0.88, 0.8)),
                egui::CornerRadius::same(1),
                Color32::TRANSPARENT,
                stroke,
                egui::StrokeKind::Inside,
            );
            closed(
                &[
                    (0.18, 0.74),
                    (0.42, 0.42),
                    (0.6, 0.62),
                    (0.7, 0.52),
                    (0.82, 0.74),
                ],
                soft,
            );
            circle(0.7, 0.34, 0.06, color);
        }
        Icon::ChevronLeft => {
            line(&[(0.62, 0.22), (0.36, 0.5), (0.62, 0.78)]);
        }
        Icon::Settings => {
            for y in [0.28, 0.5, 0.72] {
                line(&[(0.14, y), (0.86, y)]);
            }
            for (x, y) in [(0.34, 0.28), (0.66, 0.5), (0.42, 0.72)] {
                circle(x, y, 0.08, color);
            }
        }
    }
}

/// An icon as its own widget, `size` points square.
pub fn icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, color);
    }
    response
}
