//! Names written over the big blocks of the culture map.
//!
//! A label belongs to a *block*: a run of touching provinces that all have the
//! same culture holding an outright majority. The Navajo Nation is one block,
//! the Midwest another, south and west Texas a third. A province that is only a
//! plurality, or a close second, is not part of any block, so a label is never
//! written over ground that is half somebody else's.
//!
//! How much of that to show depends on the zoom, and it falls out of one rule:
//! a name is sized to fit inside its block on screen. So it scales with the
//! zoom, growing as the player zooms in and shrinking as they zoom out, without
//! a ceiling to stop it growing; and it fades in as it passes the smallest size
//! that reads, rather than popping into view. From orbit only the largest blocks
//! carry their names; zooming in lets smaller and smaller ones appear, and the
//! smallest that ever get one are blocks about the size of the Navajo Nation.
//! Anything smaller than that is never named at all, however close you look,
//! because a label over one province is clutter, not a name for a region.

use moc_map::{ProvinceId, ProvinceShape};

/// A culture has a majority in a province above this share.
pub const MAJORITY: f32 = 0.5;

/// The smallest block that is ever named, in square degrees: about the Navajo
/// Nation's majority area on the shipped map. Smaller blocks stay unlabelled.
pub const MIN_BLOCK_AREA: f32 = 6.0;

/// A block of one culture that is worth a label.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The culture's key.
    pub culture: String,
    /// Where the name goes, in world degrees: the block's centre of mass.
    pub center: [f32; 2],
    /// How much room there is for the name, in degrees: the block's bounding
    /// box shrunk by how much of that box the block actually fills, so a long
    /// thin or L-shaped block gets a smaller label than a compact one.
    pub extent: [f32; 2],
    /// The block's area in square degrees.
    pub area: f32,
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

    struct Total {
        culture: String,
        pixels: f64,
        weighted: [f64; 2],
        min: [u32; 2],
        max: [u32; 2],
    }
    let mut totals: std::collections::BTreeMap<usize, Total> = Default::default();
    for index in 0..n {
        let Some(culture) = in_block(index) else {
            continue;
        };
        let shape = &shapes[index];
        let root = find(&mut parent, index);
        let total = totals.entry(root).or_insert_with(|| Total {
            culture: culture.to_owned(),
            pixels: 0.0,
            weighted: [0.0; 2],
            min: [u32::MAX; 2],
            max: [0; 2],
        });
        let pixels = f64::from(shape.pixels);
        total.pixels += pixels;
        total.weighted[0] += f64::from(shape.center[0]) * pixels;
        total.weighted[1] += f64::from(shape.center[1]) * pixels;
        for axis in 0..2 {
            total.min[axis] = total.min[axis].min(shape.min[axis]);
            total.max[axis] = total.max[axis].max(shape.max[axis]);
        }
    }

    let pixel_area = degrees_per_pixel[0] * degrees_per_pixel[1];
    let mut blocks: Vec<Block> = totals
        .into_values()
        .filter_map(|total| {
            let area = total.pixels as f32 * pixel_area;
            if area < MIN_BLOCK_AREA {
                return None;
            }
            let box_w = (total.max[0] - total.min[0] + 1) as f32 * degrees_per_pixel[0];
            let box_h = (total.max[1] - total.min[1] + 1) as f32 * degrees_per_pixel[1];
            let fill = (area / (box_w * box_h)).clamp(0.2, 1.0).sqrt();
            Some(Block {
                culture: total.culture,
                center: [
                    (total.weighted[0] / total.pixels) as f32,
                    (total.weighted[1] / total.pixels) as f32,
                ],
                extent: [box_w * fill, box_h * fill],
                area,
            })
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

/// How a name is drawn: its size in points and how opaque it is.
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

/// How to draw a name over a block `block_width` points wide on screen, or
/// `None` to leave it out.
///
/// The size is whatever makes the name fit the block, so it follows the zoom all
/// the way in: twice the zoom, twice the lettering. Below the smallest size that
/// reads the name is dropped, and between that and a slightly larger size it
/// fades in so a label does not snap into view as the player zooms.
pub fn label_style(name: &str, block_width: f32) -> Option<LabelStyle> {
    // Proportional capitals-and-lowercase text is about this many ems per
    // character wide.
    const EM_PER_CHAR: f32 = 0.56;
    let chars = name.chars().count().max(1) as f32;
    let fits = block_width * 0.92 / (chars * EM_PER_CHAR);
    if fits < MIN_SIZE {
        return None;
    }
    Some(LabelStyle {
        size: fits.min(MAX_SIZE),
        alpha: ((fits - MIN_SIZE) / (FULL_SIZE - MIN_SIZE)).clamp(0.0, 1.0),
    })
}

/// Writes the names over the blocks, on the culture map only.
///
/// Drawn on the background layer so every panel and dialog sits on top of the
/// names, and sized from the camera each frame, so a name grows as the player
/// zooms toward its block and drops out when the block gets too small for it.
pub fn draw(ctx: &egui::Context, session: &crate::session::GameSession) {
    if session.map_mode != crate::session::MapMode::Culture {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new("culture map labels"),
    ));
    let camera = &session.camera;
    let points_per_pixel = 1.0 / ctx.pixels_per_point();
    let degrees_per_pixel = camera.world_per_pixel();
    let screen = ctx.content_rect();

    for block in session.culture_blocks() {
        let name = session.culture_name(&block.culture);
        // How wide the block is on screen, in points.
        let width = block.extent[0] / degrees_per_pixel * points_per_pixel;
        let Some(LabelStyle { size, alpha }) = label_style(&name, width) else {
            continue;
        };
        let at = camera.world_to_screen(glam::Vec2::new(block.center[0], block.center[1]));
        let at = egui::pos2(at.x * points_per_pixel, at.y * points_per_pixel);
        // Drawn while any part of the name is on screen, so a name does not
        // vanish the moment the middle of its block leaves the window.
        let text_size = egui::vec2(name.chars().count() as f32 * size * 0.56, size * 1.2);
        if !screen.intersects(egui::Rect::from_center_size(at, text_size)) {
            continue;
        }
        let font = egui::FontId::proportional(size);
        let fade = |channel: u8| (f32::from(channel) * alpha) as u8;
        // A dark edge under pale letters keeps the name readable over any of the
        // culture colours.
        for (dx, dy) in [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2)] {
            painter.text(
                at + egui::vec2(dx, dy),
                egui::Align2::CENTER_CENTER,
                &name,
                font.clone(),
                egui::Color32::from_rgba_unmultiplied(20, 16, 12, fade(200)),
            );
        }
        painter.text(
            at,
            egui::Align2::CENTER_CENTER,
            &name,
            font,
            egui::Color32::from_rgba_unmultiplied(250, 247, 238, fade(255)),
        );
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
        let shapes = vec![shape(5, [0.0, 0.0], [0, 0], [4, 0])];
        assert!(find_blocks(&leaders, &[], &shapes, ONE).is_empty());
        let big = vec![shape(6, [0.0, 0.0], [0, 0], [5, 0])];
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
    fn a_long_thin_block_gets_less_room_than_a_compact_one() {
        let compact = find_blocks(
            &[led("a", 0.9)],
            &[],
            &[shape(100, [0.0, 0.0], [0, 0], [9, 9])],
            ONE,
        );
        let thin = find_blocks(
            &[led("a", 0.9)],
            &[],
            &[shape(100, [0.0, 0.0], [0, 0], [49, 9])],
            ONE,
        );
        assert!(thin[0].extent[0] < thin[0].extent[1] * 5.0 + 0.001);
        assert!(compact[0].extent[0] > 9.0);
    }

    #[test]
    fn lettering_scales_with_the_zoom_all_the_way_in() {
        // Twice the zoom is twice the block on screen and so twice the lettering,
        // with no ceiling that stops a name growing once the block is big.
        let at = |width: f32| label_style("Midwesterner", width).expect("fits").size;
        assert!((at(300.0) / at(150.0) - 2.0).abs() < 1e-3);
        assert!((at(600.0) / at(300.0) - 2.0).abs() < 1e-3);
        assert!(
            (at(1200.0) / at(600.0) - 2.0).abs() < 1e-3,
            "still growing at 160 points"
        );
        // Only a far-out-of-range block meets the safety ceiling.
        assert_eq!(label_style("Midwesterner", 1.0e6).unwrap().size, MAX_SIZE);
    }

    #[test]
    fn a_name_fades_in_as_it_reaches_a_readable_size_instead_of_popping() {
        let alpha = |width: f32| label_style("Midwesterner", width).map(|style| style.alpha);
        assert_eq!(alpha(70.0), None, "too small to read: left out");
        let just_in = alpha(82.0).expect("just readable");
        let part_way = alpha(95.0).expect("part way");
        let full = alpha(150.0).expect("comfortably readable");
        assert!(just_in < part_way && part_way < full, "it fades in");
        assert_eq!(full, 1.0);
        // A short name fits a smaller block than a long one.
        assert!(label_style("Navajo", 70.0).is_some());
    }

    #[test]
    fn the_shipped_map_names_its_big_majority_blocks() {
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
            "the cutoff sits at the Navajo Nation's size"
        );
        assert!(
            (-111.0..-107.0).contains(&navajo.center[0])
                && (35.0..37.5).contains(&navajo.center[1])
        );

        // The Midwest is the biggest, and nothing smaller than the cutoff is named.
        assert_eq!(blocks[0].culture, "midwesterner");
        assert!(blocks.iter().all(|block| block.area >= MIN_BLOCK_AREA));
        assert!(blocks.iter().all(|block| block.culture != "other"));
        assert!(
            (8..=40).contains(&blocks.len()),
            "{} labelled blocks is the wrong order of magnitude",
            blocks.len()
        );
        // The big Alaska Native homelands are named too.
        for culture in ["inupiat", "athabaskan", "yupik"] {
            assert!(
                blocks.iter().any(|block| block.culture == culture),
                "{culture}"
            );
        }
    }
}
