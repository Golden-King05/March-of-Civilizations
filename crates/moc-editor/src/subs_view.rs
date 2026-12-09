//! The sub-province layer: `subprovinces.png` and `subprovinces.csv`, painted over the province map.
//!
//! Sub-provinces are the parts a province is cut into (see `moc_map::subprovinces`). They are painted the way
//! provinces are, one colour each, but with one rule the province map does not have: **a sub-province stays
//! inside its province**. Painting a sub-province's colour only lands on pixels that are of its own province,
//! so the two maps cannot disagree about who a pixel belongs to however the brush is swung.
//!
//! A province with no sub-provinces is whole and needs none. Add one to start cutting it up; two or more make
//! it a cut-up province, and how many there are is what decides how it is shared out when one is split off.

use std::collections::HashSet;
use std::path::Path;

use eframe::egui;

use crate::content::rgb_to_hex;

pub const IMAGE_FILE: &str = "subprovinces.png";
pub const TABLE_FILE: &str = "subprovinces.csv";

const NONE: [u8; 3] = [0, 0, 0];

/// One sub-province, as `subprovinces.csv` has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubRow {
    pub hex: String,
    pub name: String,
    /// The colour of the province it is part of.
    pub province: String,
}

/// What the brush does on the sub-province layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubTool {
    /// Lays the selected sub-province's colour, inside its province.
    Paint,
    /// Takes the selected sub-province's colour away again.
    Erase,
    /// Selects the sub-province under the pointer, or the province it is in.
    Pick,
}

/// A stroke on the layer, kept so it can be undone: (x, y, colour before, colour after).
type Stroke = Vec<(u32, u32, [u8; 3], [u8; 3])>;

pub struct SubMap {
    pub image: Option<image::RgbImage>,
    pub rows: Vec<SubRow>,
    pub texture: Option<egui::TextureHandle>,
    pub opacity: f32,
    /// The row being painted.
    pub selected: Option<usize>,
    /// The province (by colour hex) the pointer was last on, whose sub-provinces the panel lists.
    pub province: Option<String>,
    pub tool: SubTool,
    pub dirty: bool,
    /// The box of the layer that has changed since it was last put on screen.
    pub pending: Option<(u32, u32, u32, u32)>,
    undo: Vec<Stroke>,
    redo: Vec<Stroke>,
    stroke: Stroke,
    touched: HashSet<(u32, u32)>,
}

impl Default for SubMap {
    fn default() -> Self {
        Self {
            image: None,
            rows: Vec::new(),
            texture: None,
            opacity: 0.8,
            selected: None,
            province: None,
            tool: SubTool::Paint,
            dirty: false,
            pending: None,
            undo: Vec::new(),
            redo: Vec::new(),
            stroke: Vec::new(),
            touched: HashSet::new(),
        }
    }
}

impl SubMap {
    /// Reads the layer from a map folder. A folder without one starts a blank layer the size of the
    /// province map.
    pub fn load(dir: &Path, width: u32, height: u32) -> Self {
        let mut map = SubMap::default();
        let image = image::open(dir.join(IMAGE_FILE))
            .ok()
            .map(|image| image.to_rgb8())
            .filter(|image| (image.width(), image.height()) == (width, height))
            .unwrap_or_else(|| image::RgbImage::new(width, height));
        map.image = Some(image);
        if let Ok(mut reader) = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .comment(Some(b'#'))
            .flexible(true)
            .from_path(dir.join(TABLE_FILE))
        {
            for record in reader.records().flatten() {
                let field = |at: usize| record.get(at).unwrap_or_default().trim().to_owned();
                if !field(0).is_empty() {
                    map.rows.push(SubRow {
                        hex: field(0).to_uppercase(),
                        name: field(1),
                        province: field(2).to_uppercase(),
                    });
                }
            }
        }
        map
    }

    /// Writes the image and the table.
    pub fn save(&mut self, dir: &Path) -> Result<(), String> {
        let Some(image) = &self.image else {
            return Ok(());
        };
        // Nothing is written for a layer nobody has painted on and nobody has started.
        if self.rows.is_empty() && !dir.join(IMAGE_FILE).exists() {
            return Ok(());
        }
        image
            .save(dir.join(IMAGE_FILE))
            .map_err(|error| error.to_string())?;
        let mut rows = self.rows.clone();
        rows.sort_by(|a, b| a.hex.cmp(&b.hex));
        let mut writer = csv::Writer::from_path(dir.join(TABLE_FILE)).map_err(|e| e.to_string())?;
        writer
            .write_record(["hex", "name", "province"])
            .map_err(|e| e.to_string())?;
        for row in &rows {
            writer
                .write_record([&row.hex, &row.name, &row.province])
                .map_err(|e| e.to_string())?;
        }
        writer.flush().map_err(|e| e.to_string())?;
        self.dirty = false;
        Ok(())
    }

    /// The rows of a province, by position.
    pub fn of_province(&self, province: &str) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.province == province)
            .map(|(at, _)| at)
            .collect()
    }

    /// The row painted a colour, if any.
    pub fn find(&self, hex: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.hex == hex)
    }

    /// A colour no sub-province has, and that is not black.
    pub fn fresh_color(&self) -> [u8; 3] {
        let taken: HashSet<&str> = self.rows.iter().map(|row| row.hex.as_str()).collect();
        let mut next = self.rows.len() as u32 + 1;
        loop {
            let key = (next.wrapping_mul(0x9E37_79B1) >> 8) & 0x00FF_FFFF;
            let color = [(key >> 16) as u8, (key >> 8) as u8, key as u8];
            if key != 0 && !taken.contains(rgb_to_hex(color).as_str()) {
                return color;
            }
            next += 1;
        }
    }

    /// Starts a sub-province of a province, and selects it.
    pub fn add(&mut self, province: &str, name: &str) -> usize {
        let hex = rgb_to_hex(self.fresh_color());
        self.rows.push(SubRow {
            hex,
            name: name.to_owned(),
            province: province.to_owned(),
        });
        self.dirty = true;
        self.selected = Some(self.rows.len() - 1);
        self.rows.len() - 1
    }

    /// Takes a sub-province away, painting over every pixel of it, as one undoable stroke.
    pub fn remove(&mut self, at: usize) {
        let Some(row) = self.rows.get(at).cloned() else {
            return;
        };
        if let Some(image) = &mut self.image {
            let target = hex_to_rgb(&row.hex);
            let mut stroke: Stroke = Vec::new();
            for (x, y, pixel) in image.enumerate_pixels_mut() {
                if pixel.0 == target {
                    stroke.push((x, y, target, NONE));
                    *pixel = image::Rgb(NONE);
                }
            }
            if !stroke.is_empty() {
                self.undo.push(stroke);
                self.redo.clear();
            }
        }
        self.rows.remove(at);
        self.selected = None;
        self.dirty = true;
        self.texture = None;
    }

    /// Paints a round dab at `center`, in image pixels: the selected sub-province's colour, or none for the
    /// eraser, and only on pixels of the province it is part of. Returns the box of pixels touched.
    pub fn dab(
        &mut self,
        provinces: &image::RgbImage,
        center: egui::Pos2,
        radius: f32,
        erase: bool,
    ) -> Option<(u32, u32, u32, u32)> {
        let row = self.rows.get(self.selected?)?;
        let parent = hex_to_rgb(&row.province);
        let color = if erase { NONE } else { hex_to_rgb(&row.hex) };
        let image = self.image.as_mut()?;
        let (width, height) = (image.width(), image.height());
        let radius = radius.max(0.5);
        let x_min = (center.x - radius).floor().max(0.0) as u32;
        let y_min = (center.y - radius).floor().max(0.0) as u32;
        let x_max = ((center.x + radius).ceil() as i64).clamp(0, i64::from(width) - 1) as u32;
        let y_max = ((center.y + radius).ceil() as i64).clamp(0, i64::from(height) - 1) as u32;
        if x_min > x_max || y_min > y_max {
            return None;
        }
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                let (dx, dy) = (x as f32 + 0.5 - center.x, y as f32 + 0.5 - center.y);
                if dx * dx + dy * dy > radius * radius || !self.touched.insert((x, y)) {
                    continue;
                }
                // Only ever inside the province: the two maps cannot disagree about it.
                if provinces.get_pixel(x, y).0 != parent {
                    continue;
                }
                let before = image.get_pixel(x, y).0;
                if before == color {
                    continue;
                }
                self.stroke.push((x, y, before, color));
                image.put_pixel(x, y, image::Rgb(color));
            }
        }
        self.dirty = true;
        Some((x_min, y_min, x_max, y_max))
    }

    /// Notes that a box of the layer has changed, to be put on screen.
    pub fn note(&mut self, region: Option<(u32, u32, u32, u32)>) {
        let Some(new) = region else { return };
        self.pending = Some(match self.pending {
            None => new,
            Some(old) => (
                old.0.min(new.0),
                old.1.min(new.1),
                old.2.max(new.2),
                old.3.max(new.3),
            ),
        });
    }

    /// Ends the stroke in progress, so it is one thing to undo.
    pub fn finish_stroke(&mut self) {
        self.touched.clear();
        if self.stroke.is_empty() {
            return;
        }
        self.undo.push(std::mem::take(&mut self.stroke));
        self.redo.clear();
    }

    /// Takes the last stroke back. Returns the box it changed.
    pub fn undo(&mut self) -> Option<(u32, u32, u32, u32)> {
        let stroke = self.undo.pop()?;
        let bounds = self.apply(&stroke, false);
        self.redo.push(stroke);
        bounds
    }

    /// Does the last stroke taken back again.
    pub fn redo(&mut self) -> Option<(u32, u32, u32, u32)> {
        let stroke = self.redo.pop()?;
        let bounds = self.apply(&stroke, true);
        self.undo.push(stroke);
        bounds
    }

    fn apply(&mut self, stroke: &Stroke, forward: bool) -> Option<(u32, u32, u32, u32)> {
        let image = self.image.as_mut()?;
        let mut bounds = (u32::MAX, u32::MAX, 0, 0);
        for &(x, y, before, after) in stroke {
            image.put_pixel(x, y, image::Rgb(if forward { after } else { before }));
            bounds = (
                bounds.0.min(x),
                bounds.1.min(y),
                bounds.2.max(x),
                bounds.3.max(y),
            );
        }
        self.dirty = true;
        Some(bounds)
    }

    /// The sub-province at a pixel, by position in `rows`.
    pub fn at(&self, x: u32, y: u32) -> Option<usize> {
        let image = self.image.as_ref()?;
        if x >= image.width() || y >= image.height() {
            return None;
        }
        let color = image.get_pixel(x, y).0;
        (color != NONE)
            .then(|| self.find(&rgb_to_hex(color)))
            .flatten()
    }

    /// Puts the layer on screen: the whole texture the first time, and a box of it after a stroke.
    pub fn sync(&mut self, ctx: &egui::Context, region: Option<(u32, u32, u32, u32)>) {
        let Some(image) = &self.image else { return };
        let (width, height) = (image.width(), image.height());
        let region = region.map(|(x0, y0, x1, y1)| {
            (
                x0.min(width - 1),
                y0.min(height - 1),
                x1.min(width - 1),
                y1.min(height - 1),
            )
        });
        match (&mut self.texture, region) {
            (Some(texture), Some((x0, y0, x1, y1))) => {
                texture.set_partial(
                    [x0 as usize, y0 as usize],
                    layer_image(image, x0, y0, x1, y1),
                    egui::TextureOptions::NEAREST,
                );
            }
            (None, _) => {
                self.texture = Some(ctx.load_texture(
                    "subprovince-layer",
                    layer_image(image, 0, 0, image.width() - 1, image.height() - 1),
                    egui::TextureOptions::NEAREST,
                ));
            }
            _ => {}
        }
    }
}

/// A box of the layer as pixels to draw: the painted ones opaque and the rest clear.
fn layer_image(image: &image::RgbImage, x0: u32, y0: u32, x1: u32, y1: u32) -> egui::ColorImage {
    let (width, height) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
    let mut pixels = Vec::with_capacity(width * height);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let [r, g, b] = image.get_pixel(x, y).0;
            pixels.push(if [r, g, b] == NONE {
                egui::Color32::TRANSPARENT
            } else {
                egui::Color32::from_rgb(r, g, b)
            });
        }
    }
    egui::ColorImage::new([width, height], pixels)
}

/// `RRGGBB` as a colour; black for anything that is not one.
pub fn hex_to_rgb(hex: &str) -> [u8; 3] {
    let hex = hex.trim().trim_start_matches('#');
    match u32::from_str_radix(hex, 16) {
        Ok(key) if hex.len() == 6 => [(key >> 16) as u8, (key >> 8) as u8, key as u8],
        _ => NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 6x2 province map: province `AA0000` on the left three columns, `00AA00` on the right three.
    fn provinces() -> image::RgbImage {
        let mut image = image::RgbImage::new(6, 2);
        for (x, _, pixel) in image.enumerate_pixels_mut() {
            *pixel = image::Rgb(if x < 3 { [170, 0, 0] } else { [0, 170, 0] });
        }
        image
    }

    fn map() -> SubMap {
        SubMap {
            image: Some(image::RgbImage::new(6, 2)),
            ..SubMap::default()
        }
    }

    #[test]
    fn a_sub_province_is_painted_only_inside_its_own_province() {
        let provinces = provinces();
        let mut map = map();
        map.add("AA0000", "Left");
        // A big dab across the border between the two provinces.
        map.dab(&provinces, egui::pos2(3.0, 1.0), 4.0, false);
        map.finish_stroke();
        let color = hex_to_rgb(&map.rows[0].hex);
        let image = map.image.as_ref().unwrap();
        for (x, _, pixel) in image.enumerate_pixels() {
            if x < 3 {
                assert_eq!(pixel.0, color, "column {x}");
            } else {
                assert_eq!(pixel.0, NONE, "column {x} is another province");
            }
        }
    }

    #[test]
    fn painting_can_be_undone_and_redone_and_the_eraser_takes_it_away() {
        let provinces = provinces();
        let mut map = map();
        map.add("AA0000", "Left");
        map.dab(&provinces, egui::pos2(1.0, 1.0), 2.0, false);
        map.finish_stroke();
        let painted = map.image.as_ref().unwrap().clone();
        assert!(painted.pixels().any(|pixel| pixel.0 != NONE));
        map.dab(&provinces, egui::pos2(1.0, 1.0), 5.0, true);
        map.finish_stroke();
        assert!(
            map.image
                .as_ref()
                .unwrap()
                .pixels()
                .all(|pixel| pixel.0 == NONE)
        );
        map.undo();
        assert_eq!(map.image.as_ref().unwrap(), &painted);
        map.undo();
        assert!(
            map.image
                .as_ref()
                .unwrap()
                .pixels()
                .all(|pixel| pixel.0 == NONE)
        );
        map.redo();
        assert_eq!(map.image.as_ref().unwrap(), &painted);
    }

    #[test]
    fn every_sub_gets_its_own_colour_and_removing_one_clears_its_pixels() {
        let provinces = provinces();
        let mut map = map();
        let first = map.add("AA0000", "One");
        map.add("AA0000", "Two");
        assert_ne!(map.rows[0].hex, map.rows[1].hex);
        assert_eq!(map.of_province("AA0000"), vec![0, 1]);
        map.selected = Some(first);
        map.dab(&provinces, egui::pos2(1.0, 1.0), 3.0, false);
        map.finish_stroke();
        assert_eq!(map.at(1, 1), Some(0));
        map.remove(first);
        assert_eq!(map.rows.len(), 1);
        assert!(
            map.image
                .as_ref()
                .unwrap()
                .pixels()
                .all(|pixel| pixel.0 == NONE)
        );
    }
}
