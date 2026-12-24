//! Names written over the big blocks of the culture map.
//!
//! A label belongs to a *block*: a run of touching provinces that all have the
//! same culture holding an outright majority. The Navajo Nation is one block,
//! the Midwest another, south and west Texas a third. A province that is only a
//! plurality, or a close second, is not part of any block, so a label is never
//! written over ground that is half somebody else's.
//!
//! Like the names on an atlas, a label follows its block rather than sitting on
//! its middle. Each block gets a *spine*: a curve through its provinces along its
//! long axis, bent to follow where the block bends. The name is laid out letter by
//! letter along the spine, spaced out so it runs from one end of the block to the
//! other, and sized to the block's thickness, so "Midwesterner" spreads across the
//! whole Midwest and a thin curving block gets a thin curving name.
//!
//! How much of that to show depends on the zoom, and it falls out of one rule:
//! a name is sized to fit its block on screen. So it scales with the zoom,
//! growing as the player zooms in and shrinking as they zoom out, and it fades in
//! as it passes the smallest size that reads, rather than popping into view. From
//! orbit only the largest blocks carry their names; zooming in lets smaller and
//! smaller ones appear, and the smallest that ever get one are blocks about the
//! size of the Navajo Nation. Anything smaller than that is never named at all,
//! however close you look, because a label over one province is clutter, not a
//! name for a region.

use moc_map::{ProvinceId, ProvinceShape};

/// A culture has a majority in a province above this share.
pub const MAJORITY: f32 = 0.5;

/// The smallest block that is ever named, in square degrees: about the Navajo
/// Nation's majority area on the shipped map (a little under six before the Latino
/// peoples were written into every province, and 5.4 after). Smaller blocks stay unlabelled.
pub const MIN_BLOCK_AREA: f32 = 5.0;

/// How many points make up a spine. Enough to follow a bend smoothly.
const SPINE_POINTS: usize = 24;

/// A block of one culture that is worth a label.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The culture's key.
    pub culture: String,
    /// The block's centre of mass, in world degrees.
    pub center: [f32; 2],
    /// The curve the name follows, in world degrees, from where the name starts to
    /// where it ends. It runs along the block's long axis, bent through its
    /// provinces, and is oriented so a name along it reads left to right (or, for
    /// a block that runs north to south, upward).
    pub spine: Vec<[f32; 2]>,
    /// How thick the block is across its spine, in degrees: its area divided by
    /// its length. Limits how tall the lettering can be.
    pub thickness: f32,
    /// The block's area in square degrees.
    pub area: f32,
}

/// One province of a block, as the block's geometry needs it.
struct Part {
    center: [f32; 2],
    pixels: f32,
}

/// Finds the labelled blocks.
///
/// `leaders` has one entry per province, indexed by [`ProvinceId`]: the leading
/// culture and its share, or `None` for a province with no people (water).
/// `shapes` is indexed the same way. `degrees_per_pixel` converts the raster's
/// pixels to degrees on each axis.
pub fn find_blocks(
    leaders: &[Option<(String, f32)>],
    adjacency: &[(ProvinceId, ProvinceId)],
    shapes: &[ProvinceShape],
    degrees_per_pixel: [f32; 2],
) -> Vec<Block> {
    let n = leaders.len().min(shapes.len());
    let in_block = |index: usize| -> Option<&str> {
        let (culture, share) = leaders.get(index)?.as_ref()?;
        (*share >= MAJORITY
            && culture != moc_map::cultures::FALLBACK
            && shapes.get(index).is_some_and(|shape| shape.pixels > 0))
        .then_some(culture.as_str())
    };

    // Union the provinces that touch and share a majority culture.
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut index: usize) -> usize {
        while parent[index] != index {
            parent[index] = parent[parent[index]];
            index = parent[index];
        }
        index
    }
    for &(a, b) in adjacency {
        let (a, b) = (a.index(), b.index());
        if a >= n || b >= n {
            continue;
        }
        if let (Some(ca), Some(cb)) = (in_block(a), in_block(b))
            && ca == cb
        {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            if ra != rb {
                parent[ra] = rb;
            }
        }
    }

    let mut groups: std::collections::BTreeMap<usize, (String, Vec<Part>)> = Default::default();
    for index in 0..n {
        let Some(culture) = in_block(index) else {
            continue;
        };
        let shape = &shapes[index];
        let root = find(&mut parent, index);
        groups
            .entry(root)
            .or_insert_with(|| (culture.to_owned(), Vec::new()))
            .1
            .push(Part {
                center: shape.center,
                pixels: shape.pixels as f32,
            });
    }

    let pixel_area = degrees_per_pixel[0] * degrees_per_pixel[1];
    let mut blocks: Vec<Block> = groups
        .into_values()
        .filter_map(|(culture, parts)| {
            let area = parts.iter().map(|part| part.pixels).sum::<f32>() * pixel_area;
            (area >= MIN_BLOCK_AREA).then(|| shape_block(culture, &parts, area, pixel_area))
        })
        .collect();
    // Biggest first, so overlapping labels are drawn largest underneath.
    blocks.sort_by(|a, b| {
        b.area
            .partial_cmp(&a.area)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    blocks
}

/// Works out a block's spine and thickness from the provinces that make it up.
fn shape_block(culture: String, parts: &[Part], area: f32, pixel_area: f32) -> Block {
    let total: f32 = parts.iter().map(|part| part.pixels).sum();
    let mean = [
        parts
            .iter()
            .map(|part| part.center[0] * part.pixels)
            .sum::<f32>()
            / total,
        parts
            .iter()
            .map(|part| part.center[1] * part.pixels)
            .sum::<f32>()
            / total,
    ];

    // The long axis: the principal axis of the provinces' centres, weighted by
    // size.
    let (mut sxx, mut sxy, mut syy) = (0.0f32, 0.0f32, 0.0f32);
    for part in parts {
        let (dx, dy) = (part.center[0] - mean[0], part.center[1] - mean[1]);
        sxx += part.pixels * dx * dx;
        sxy += part.pixels * dx * dy;
        syy += part.pixels * dy * dy;
    }
    let theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let mut axis = [theta.cos(), theta.sin()];
    // A name reads left to right, so run the axis that way; a block that runs
    // mostly north to south is read upward instead of tipping the name over.
    let vertical = axis[1].abs() > 0.9;
    if (vertical && axis[1] < 0.0) || (!vertical && axis[0] < 0.0) {
        axis = [-axis[0], -axis[1]];
    }
    let perp = [-axis[1], axis[0]];

    // Each province's position along and across the axis, and how far it reaches
    // along it (half its width, from its area).
    let placed: Vec<(f32, f32, f32, f32)> = parts
        .iter()
        .map(|part| {
            let (dx, dy) = (part.center[0] - mean[0], part.center[1] - mean[1]);
            let reach = 0.5 * (part.pixels * pixel_area).sqrt();
            (
                dx * axis[0] + dy * axis[1],
                dx * perp[0] + dy * perp[1],
                part.pixels,
                reach,
            )
        })
        .collect();
    let u_min = placed
        .iter()
        .map(|&(u, _, _, reach)| u - reach)
        .fold(f32::MAX, f32::min);
    let u_max = placed
        .iter()
        .map(|&(u, _, _, reach)| u + reach)
        .fold(f32::MIN, f32::max);
    let length = (u_max - u_min).max(f32::EPSILON);
    let thickness = area / length;

    // Bend the spine through the provinces: across-axis offset as a quadratic in
    // along-axis position, fitted by weighted least squares, and never allowed to
    // swing further than half the block is thick.
    let fit = fit_quadratic(&placed, u_min, u_max);
    let limit = 0.5 * thickness;
    let margin = 0.04 * length;
    let spine = (0..SPINE_POINTS)
        .map(|step| {
            let t = step as f32 / (SPINE_POINTS - 1) as f32;
            let u = (u_min + margin) + t * (length - 2.0 * margin);
            let v = fit(u).clamp(-limit, limit);
            [
                mean[0] + u * axis[0] + v * perp[0],
                mean[1] + u * axis[1] + v * perp[1],
            ]
        })
        .collect();

    Block {
        culture,
        center: mean,
        spine,
        thickness,
        area,
    }
}

/// A weighted least-squares quadratic through `(u, v)` samples, as a function.
/// With fewer than four provinces there is nothing to bend through, and the
/// result is flat.
fn fit_quadratic(
    placed: &[(f32, f32, f32, f32)],
    u_min: f32,
    u_max: f32,
) -> impl Fn(f32) -> f32 + use<> {
    let mid = 0.5 * (u_min + u_max);
    let half = (0.5 * (u_max - u_min)).max(f32::EPSILON);
    let mut coefficients = [0.0f32; 3];
    if placed.len() >= 4 {
        // Normal equations for v = c0 + c1 x + c2 x^2, with x scaled to [-1, 1].
        let mut matrix = [[0.0f64; 4]; 3];
        for &(u, v, weight, _) in placed {
            let x = f64::from((u - mid) / half);
            let basis = [1.0, x, x * x];
            for row in 0..3 {
                for col in 0..3 {
                    matrix[row][col] += f64::from(weight) * basis[row] * basis[col];
                }
                matrix[row][3] += f64::from(weight) * basis[row] * f64::from(v);
            }
        }
        // Gaussian elimination, three unknowns.
        let mut solvable = true;
        for pivot in 0..3 {
            let best = (pivot..3)
                .max_by(|&a, &b| {
                    matrix[a][pivot]
                        .abs()
                        .partial_cmp(&matrix[b][pivot].abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(pivot);
            if matrix[best][pivot].abs() < 1e-9 {
                solvable = false;
                break;
            }
            matrix.swap(pivot, best);
            for row in (pivot + 1)..3 {
                let factor = matrix[row][pivot] / matrix[pivot][pivot];
                for col in pivot..4 {
                    matrix[row][col] -= factor * matrix[pivot][col];
                }
            }
        }
        if solvable {
            let mut solution = [0.0f64; 3];
            for row in (0..3).rev() {
                let known: f64 = ((row + 1)..3)
                    .map(|col| matrix[row][col] * solution[col])
                    .sum();
                solution[row] = (matrix[row][3] - known) / matrix[row][row];
            }
            coefficients = solution.map(|value| value as f32);
        }
    }
    move |u| {
        let x = (u - mid) / half;
        coefficients[0] + coefficients[1] * x + coefficients[2] * x * x
    }
}

/// How a name is drawn: the height of its letters in points, and how opaque it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelStyle {
    pub size: f32,
    /// 0 to 1: how far the name has faded in.
    pub alpha: f32,
}

/// The smallest size, in points, at which a name reads at all.
const MIN_SIZE: f32 = 11.0;
/// The size at which a name has finished fading in.
const FULL_SIZE: f32 = 17.0;
/// A ceiling that is only there so a block deep under the camera cannot ask the
/// font system for a glyph the size of a building; far past any normal view.
const MAX_SIZE: f32 = 260.0;
/// Proportional capitals-and-lowercase text is about this many ems per character
/// wide.
const EM_PER_CHAR: f32 = 0.56;
/// The tallest the lettering may be, as a share of how thick the block is, so a
/// name sits inside its block instead of spilling over its edges.
const THICKNESS_SHARE: f32 = 0.30;

/// How to draw a name over a block whose spine is `length` points long on screen
/// and which is `thickness` points thick, or `None` to leave it out.
///
/// The letters are as tall as the block's thickness allows, or as the name can
/// be without outrunning the spine, whichever is smaller. Both grow with the
/// zoom, so the lettering follows it the whole way in: twice the zoom, twice the
/// lettering. Below the smallest size that reads the name is dropped, and between
/// that and a slightly larger size it fades in so a label does not snap into view
/// as the player zooms.
pub fn label_style(name: &str, length: f32, thickness: f32) -> Option<LabelStyle> {
    let chars = name.chars().count().max(1) as f32;
    let by_length = length * 0.94 / (chars * EM_PER_CHAR);
    let by_thickness = thickness * THICKNESS_SHARE;
    let fits = by_length.min(by_thickness);
    if fits < MIN_SIZE {
        return None;
    }
    Some(LabelStyle {
        size: fits.min(MAX_SIZE),
        alpha: ((fits - MIN_SIZE) / (FULL_SIZE - MIN_SIZE)).clamp(0.0, 1.0),
    })
}

/// The gap to leave between letters, in points, so that a name whose letters
/// take `natural` points together spreads to fill `length` points of spine.
///
/// Zero when the name already fills it, never negative, and never more than a
/// couple of letter-heights, so a short name in a huge block is spaced out like an
/// atlas label and not scattered.
pub fn letter_gap(natural: f32, length: f32, size: f32, letters: usize) -> f32 {
    if letters < 2 {
        return 0.0;
    }
    ((length * 0.94 - natural) / (letters - 1) as f32).clamp(0.0, 1.6 * size)
}

/// The point at `distance` along a polyline, and the direction it is heading
/// there in radians clockwise from "right" in screen space (y down).
pub fn point_along(path: &[[f32; 2]], distance: f32) -> ([f32; 2], f32) {
    let mut remaining = distance.max(0.0);
    let mut last_direction = 0.0;
    for window in path.windows(2) {
        let (a, b) = (window[0], window[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let segment = (dx * dx + dy * dy).sqrt();
        if segment <= f32::EPSILON {
            continue;
        }
        last_direction = dy.atan2(dx);
        if remaining <= segment {
            let t = remaining / segment;
            return ([a[0] + dx * t, a[1] + dy * t], last_direction);
        }
        remaining -= segment;
    }
    (path.last().copied().unwrap_or([0.0, 0.0]), last_direction)
}

/// Total length of a polyline.
pub fn path_length(path: &[[f32; 2]]) -> f32 {
    path.windows(2)
        .map(|window| {
            let (dx, dy) = (window[1][0] - window[0][0], window[1][1] - window[0][1]);
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

/// Writes the names over the blocks, on the culture map only.
///
/// Drawn on the background layer so every panel and dialog sits on top of the
/// names. Sized and laid out from the camera each frame, so a name grows as the
/// player zooms toward its block, follows the block's curve, and drops out when
/// the block gets too small for it.
pub fn draw(ctx: &egui::Context, session: &crate::session::GameSession, free: egui::Rect) {
    use crate::session::MapMode;
    if !matches!(session.map_mode, MapMode::Culture | MapMode::Language) {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new("culture map labels"),
    ));
    let painter = painter.with_clip_rect(free);
    let camera = &session.camera;
    let points_per_pixel = 1.0 / ctx.pixels_per_point();
    let degrees_per_pixel = camera.world_per_pixel();
    let points_per_degree = points_per_pixel / degrees_per_pixel;
    let screen = ctx.content_rect();

    for block in session.map_blocks() {
        // The spine in screen points.
        let path: Vec<[f32; 2]> = block
            .spine
            .iter()
            .map(|point| {
                let at = camera.world_to_screen(glam::Vec2::new(point[0], point[1]));
                [at.x * points_per_pixel, at.y * points_per_pixel]
            })
            .collect();
        let length = path_length(&path);
        let thickness = block.thickness * points_per_degree;
        let name = session.block_name(&block.culture);
        let Some(LabelStyle { size, alpha }) = label_style(&name, length, thickness) else {
            continue;
        };

        // Drawn while any part of the block's spine is on screen, so a name does
        // not vanish the moment the middle of its block leaves the window.
        let (mut low, mut high) = (
            egui::pos2(f32::MAX, f32::MAX),
            egui::pos2(f32::MIN, f32::MIN),
        );
        for point in &path {
            low = low.min(egui::pos2(point[0], point[1]));
            high = high.max(egui::pos2(point[0], point[1]));
        }
        if !screen.intersects(egui::Rect::from_min_max(low, high).expand(size)) {
            continue;
        }

        let font = egui::FontId::proportional(size);
        let fade = |channel: u8| (f32::from(channel) * alpha) as u8;
        let ink = egui::Color32::from_rgba_unmultiplied(250, 247, 238, fade(255));
        let edge = egui::Color32::from_rgba_unmultiplied(20, 16, 12, fade(200));

        // Each letter is its own piece of text, so each can sit on the curve and
        // turn with it.
        let letters: Vec<char> = name.chars().collect();
        let widths: Vec<f32> = letters
            .iter()
            .map(|letter| {
                painter
                    .layout_no_wrap(letter.to_string(), font.clone(), ink)
                    .size()
                    .x
            })
            .collect();
        let natural: f32 = widths.iter().sum();
        let gap = letter_gap(natural, length, size, letters.len());
        let total = natural + gap * letters.len().saturating_sub(1) as f32;
        let mut travelled = (length - total) * 0.5;

        for (letter, width) in letters.iter().zip(&widths) {
            let (point, angle) = point_along(&path, travelled + width * 0.5);
            travelled += width + gap;
            if letter.is_whitespace() {
                continue;
            }
            let at = egui::pos2(point[0], point[1]);
            // A dark edge under pale letters keeps the name readable over any of
            // the culture colours.
            for (dx, dy) in [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2)] {
                let galley = painter.layout_no_wrap(letter.to_string(), font.clone(), edge);
                painter.add(
                    egui::epaint::TextShape::new(at + egui::vec2(dx, dy), galley, edge)
                        .with_angle_and_anchor(angle, egui::Align2::CENTER_CENTER),
                );
            }
            let galley = painter.layout_no_wrap(letter.to_string(), font.clone(), ink);
            painter.add(
                egui::epaint::TextShape::new(at, galley, ink)
                    .with_angle_and_anchor(angle, egui::Align2::CENTER_CENTER),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(pixels: u32, center: [f32; 2], min: [u32; 2], max: [u32; 2]) -> ProvinceShape {
        ProvinceShape {
            pixels,
            min,
            max,
            center,
        }
    }

    fn led(culture: &str, share: f32) -> Option<(String, f32)> {
        Some((culture.to_owned(), share))
    }

    fn pair(a: u16, b: u16) -> (ProvinceId, ProvinceId) {
        (ProvinceId(a.into()), ProvinceId(b.into()))
    }

    // One pixel = one degree squared, so a province of 4 pixels is 4 square degrees.
    const ONE: [f32; 2] = [1.0, 1.0];

    /// A chain of equal square provinces of one culture, touching in order.
    fn chain(centers: &[[f32; 2]]) -> Vec<Block> {
        let leaders: Vec<_> = centers.iter().map(|_| led("a", 0.9)).collect();
        let shapes: Vec<_> = centers
            .iter()
            .map(|center| shape(16, *center, [0, 0], [3, 3]))
            .collect();
        let adjacency: Vec<_> = (1..centers.len())
            .map(|i| pair(i as u16 - 1, i as u16))
            .collect();
        find_blocks(&leaders, &adjacency, &shapes, ONE)
    }

    #[test]
    fn touching_provinces_with_the_same_majority_are_one_block() {
        let leaders = vec![led("navajo", 0.7), led("navajo", 0.6), led("navajo", 0.9)];
        let shapes = vec![
            shape(4, [0.0, 0.0], [0, 0], [1, 1]),
            shape(4, [2.0, 0.0], [2, 0], [3, 1]),
            shape(4, [4.0, 0.0], [4, 0], [5, 1]),
        ];
        let blocks = find_blocks(&leaders, &[pair(0, 1), pair(1, 2)], &shapes, ONE);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].culture, "navajo");
        assert_eq!(blocks[0].area, 12.0);
        // The centre of mass of three equal provinces in a row is the middle one.
        assert!((blocks[0].center[0] - 2.0).abs() < 1e-4);
    }

    #[test]
    fn only_a_majority_makes_a_block() {
        // A plurality (45%) is not a block, however big: a label there would sit
        // over ground that is more than half somebody else's.
        let leaders = vec![led("dixie", 0.45), led("dixie", 0.48)];
        let shapes = vec![
            shape(40, [0.0, 0.0], [0, 0], [9, 3]),
            shape(40, [10.0, 0.0], [10, 0], [19, 3]),
        ];
        assert!(find_blocks(&leaders, &[pair(0, 1)], &shapes, ONE).is_empty());
    }

    #[test]
    fn different_cultures_or_a_gap_make_different_blocks() {
        let leaders = vec![led("navajo", 0.8), led("apache", 0.8), led("navajo", 0.8)];
        let shapes = vec![
            shape(10, [0.0, 0.0], [0, 0], [4, 1]),
            shape(10, [5.0, 0.0], [5, 0], [9, 1]),
            shape(10, [10.0, 0.0], [10, 0], [14, 1]),
        ];
        let blocks = find_blocks(&leaders, &[pair(0, 1), pair(1, 2)], &shapes, ONE);
        assert_eq!(blocks.len(), 3, "the two Navajo halves are not adjacent");
    }

    #[test]
    fn a_block_smaller_than_the_navajo_nation_is_never_named() {
        let leaders = vec![led("lakota", 0.9)];
        let shapes = vec![shape(4, [0.0, 0.0], [0, 0], [3, 0])];
        assert!(find_blocks(&leaders, &[], &shapes, ONE).is_empty());
        let big = vec![shape(5, [0.0, 0.0], [0, 0], [4, 0])];
        assert_eq!(find_blocks(&leaders, &[], &big, ONE).len(), 1);
    }

    #[test]
    fn the_placeholder_and_empty_provinces_are_never_named() {
        let leaders = vec![led(moc_map::cultures::FALLBACK, 1.0), None];
        let shapes = vec![
            shape(100, [0.0, 0.0], [0, 0], [9, 9]),
            shape(100, [0.0, 0.0], [0, 0], [9, 9]),
        ];
        assert!(find_blocks(&leaders, &[pair(0, 1)], &shapes, ONE).is_empty());
    }

    #[test]
    fn a_wide_block_gets_a_level_spine_that_runs_from_end_to_end() {
        // Five provinces in a row, each four degrees across: the block spans
        // twenty degrees, and the name should too.
        let blocks = chain(&[[0.0, 0.0], [4.0, 0.0], [8.0, 0.0], [12.0, 0.0], [16.0, 0.0]]);
        let spine = &blocks[0].spine;
        let first = spine.first().unwrap();
        let last = spine.last().unwrap();
        assert!(first[0] < last[0], "the name reads left to right");
        assert!(
            last[0] - first[0] > 17.0,
            "the spine runs nearly edge to edge, got {}",
            last[0] - first[0]
        );
        assert!(
            spine.iter().all(|point| point[1].abs() < 0.2),
            "a straight row of provinces gives a level spine"
        );
    }

    #[test]
    fn a_block_that_runs_north_to_south_is_read_upward() {
        let blocks = chain(&[[0.0, 0.0], [0.0, 4.0], [0.0, 8.0], [0.0, 12.0], [0.0, 16.0]]);
        let spine = &blocks[0].spine;
        assert!(spine.last().unwrap()[1] > spine.first().unwrap()[1]);
        assert!(spine.iter().all(|point| point[0].abs() < 0.2));
    }

    #[test]
    fn a_bent_block_gets_a_bent_spine() {
        // Provinces along an arch: the spine should bow up in the middle too.
        let blocks = chain(&[
            [0.0, 0.0],
            [3.0, 2.5],
            [6.0, 4.0],
            [9.0, 4.0],
            [12.0, 2.5],
            [15.0, 0.0],
        ]);
        let spine = &blocks[0].spine;
        let ends = (spine.first().unwrap()[1] + spine.last().unwrap()[1]) / 2.0;
        let middle = spine[spine.len() / 2][1];
        assert!(
            middle - ends > 1.5,
            "the middle of the spine should rise above its ends, by {}",
            middle - ends
        );
    }

    #[test]
    fn a_spine_never_swings_outside_its_block() {
        let blocks = chain(&[
            [0.0, 0.0],
            [3.0, 9.0],
            [6.0, -9.0],
            [9.0, 9.0],
            [12.0, -9.0],
            [15.0, 0.0],
        ]);
        let block = &blocks[0];
        // However wildly the provinces zig-zag, the spine stays inside the ground
        // they cover (centres from 0 to 15 across and -9 to 9 up, each province
        // two degrees either side of its centre).
        for point in &block.spine {
            assert!(point[0].is_finite() && point[1].is_finite());
            assert!(
                (-2.0..=17.0).contains(&point[0]) && (-11.0..=11.0).contains(&point[1]),
                "{point:?} is outside the block"
            );
        }
    }

    #[test]
    fn a_single_province_block_has_a_straight_spine() {
        let leaders = vec![led("lakota", 0.9)];
        let shapes = vec![shape(100, [5.0, 5.0], [0, 0], [9, 9])];
        let blocks = find_blocks(&leaders, &[], &shapes, ONE);
        assert_eq!(blocks[0].spine.len(), SPINE_POINTS);
        let first = blocks[0].spine[0];
        assert!(
            blocks[0]
                .spine
                .iter()
                .all(|point| (point[1] - first[1]).abs() < 1e-3)
        );
    }

    #[test]
    fn lettering_scales_with_the_zoom_all_the_way_in() {
        // Twice the zoom is twice the block on screen and so twice the lettering,
        // with no ceiling that stops a name growing once the block is big.
        let at = |zoom: f32| {
            label_style("Midwesterner", 400.0 * zoom, 120.0 * zoom)
                .expect("fits")
                .size
        };
        assert!((at(1.0) / at(0.5) - 2.0).abs() < 1e-3);
        assert!((at(2.0) / at(1.0) - 2.0).abs() < 1e-3);
        assert!(
            (at(4.0) / at(2.0) - 2.0).abs() < 1e-3,
            "still growing at 4x"
        );
        // Only a far-out-of-range block meets the safety ceiling.
        assert_eq!(
            label_style("Midwesterner", 1.0e7, 1.0e7).unwrap().size,
            MAX_SIZE
        );
    }

    #[test]
    fn lettering_is_never_taller_than_the_block_is_thick() {
        let thick = label_style("Navajo", 400.0, 200.0).unwrap().size;
        let thin = label_style("Navajo", 400.0, 60.0).unwrap().size;
        assert!(thin < thick, "a thin block gets smaller lettering");
        assert!(thin <= 60.0 * THICKNESS_SHARE + 1e-3);
        // A long name in a short block is limited by the spine instead.
        let squeezed = label_style("Mexican American", 150.0, 500.0).unwrap().size;
        assert!(squeezed <= 150.0 * 0.94 / (16.0 * EM_PER_CHAR) + 1e-3);
    }

    #[test]
    fn a_name_fades_in_as_it_reaches_a_readable_size_instead_of_popping() {
        let alpha = |thickness: f32| label_style("Navajo", 1000.0, thickness).map(|s| s.alpha);
        assert_eq!(alpha(30.0), None, "too small to read: left out");
        let just_in = alpha(38.0).expect("just readable");
        let part_way = alpha(46.0).expect("part way");
        let full = alpha(100.0).expect("comfortably readable");
        assert!(just_in < part_way && part_way < full, "it fades in");
        assert_eq!(full, 1.0);
    }

    #[test]
    fn letters_spread_to_fill_the_spine_without_scattering() {
        // A name that already fills its spine gets no extra gap.
        assert_eq!(letter_gap(200.0, 200.0, 20.0, 8), 0.0);
        // One that is shorter is spaced out to run most of the way along it.
        let gap = letter_gap(100.0, 300.0, 20.0, 8);
        assert!(gap > 0.0);
        let filled = 100.0 + gap * 7.0;
        assert!(filled > 0.9 * 300.0 * 0.94 && filled <= 300.0, "{filled}");
        // But a short word in an enormous block is capped, not scattered.
        assert_eq!(letter_gap(60.0, 3000.0, 20.0, 6), 1.6 * 20.0);
        assert_eq!(letter_gap(60.0, 3000.0, 20.0, 1), 0.0);
    }

    #[test]
    fn a_point_along_a_bent_path_turns_with_it() {
        let path = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(path_length(&path), 20.0);
        let (at, angle) = point_along(&path, 5.0);
        assert_eq!(at, [5.0, 0.0]);
        assert!(angle.abs() < 1e-5, "heading right");
        let (at, angle) = point_along(&path, 15.0);
        assert_eq!(at, [10.0, 5.0]);
        assert!(
            (angle - std::f32::consts::FRAC_PI_2).abs() < 1e-5,
            "heading down the screen after the bend"
        );
        // Past the end, it stays at the end.
        assert_eq!(point_along(&path, 99.0).0, [10.0, 10.0]);
    }

    #[test]
    fn the_shipped_map_names_its_big_majority_blocks_along_their_curves() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let world = crate::world::WorldMap::load(&assets).expect("the shipped map must load");
        let provinces = world.provinces.as_ref().expect("provinces");
        let leaders: Vec<Option<(String, f32)>> = provinces
            .hierarchy
            .provinces()
            .iter()
            .map(|province| {
                if province.is_water {
                    return None;
                }
                provinces
                    .cultures
                    .of(province.id, 2016)
                    .first()
                    .map(|share| (share.culture.clone(), share.share))
            })
            .collect();
        let raster = &provinces.raster;
        let blocks = find_blocks(
            &leaders,
            raster.adjacency(),
            raster.shapes(),
            [
                360.0 / raster.width() as f32,
                180.0 / raster.height() as f32,
            ],
        );

        // The Navajo Nation is one block, and about as small as a block gets.
        let navajo = blocks
            .iter()
            .find(|block| block.culture == "navajo")
            .expect("the Navajo Nation is a majority block");
        assert!(navajo.area >= MIN_BLOCK_AREA);
        assert!(
            navajo.area < MIN_BLOCK_AREA * 1.5,
            "the cutoff sits at the Navajo Nation's size, which is {}",
            navajo.area
        );
        assert!(
            (-111.0..-107.0).contains(&navajo.center[0])
                && (35.0..37.5).contains(&navajo.center[1])
        );

        // The Midwest is one of the biggest blocks of North America, with the Canadian
        // Prairies (the Amazon and the Brazilian Northeast are bigger still), and nothing
        // smaller than the cutoff is named.
        let midwest = blocks
            .iter()
            .position(|block| block.culture == "midwesterner")
            .expect("the Midwest is a block");
        assert!(midwest <= 9, "the Midwest is among the ten biggest blocks");
        assert!(blocks[midwest].area > 150.0);
        assert!(
            blocks[..12]
                .iter()
                .any(|block| block.culture == "prairie_canadian"),
            "so is the Prairies"
        );
        assert!(blocks.iter().all(|block| block.area >= MIN_BLOCK_AREA));
        assert!(blocks.iter().all(|block| block.culture != "other"));
        assert!(
            (8..=300).contains(&blocks.len()),
            "{} labelled blocks is the wrong order of magnitude",
            blocks.len()
        );
        for culture in ["inupiat", "athabaskan", "yupik"] {
            assert!(
                blocks.iter().any(|block| block.culture == culture),
                "{culture}"
            );
        }

        // "Midwesterner" spreads across the Midwest rather than sitting at its
        // centre: the spine runs most of the block's width, left to right.
        let midwest = &blocks[midwest];
        let (first, last) = (midwest.spine[0], *midwest.spine.last().unwrap());
        assert!(first[0] < last[0], "read left to right");
        assert!(
            last[0] - first[0] > 15.0,
            "the Midwesterner label spans {} degrees of longitude",
            last[0] - first[0]
        );
        assert!(
            (-114.0..-92.0).contains(&first[0]) && (-100.0..-80.0).contains(&last[0]),
            "from the high Plains to the Great Lakes: {first:?} to {last:?}"
        );
        // Every block has a full spine.
        assert!(blocks.iter().all(|block| block.spine.len() == SPINE_POINTS));
    }
}
