//! GeoJSON guide layers: outlines drawn over the province raster to work from.
//!
//! A guide is a reference, not content. The map editor edits `provinces.png`
//! and the CSVs; a guide is a `.geojson` file of outlines that sits on top of
//! the canvas so the person painting can see where something needs doing. The
//! one that ships is `split_guide.geojson`, the provinces that hide real
//! differences and should be cut into several, written by `generate-split-guide`
//! — but any GeoJSON in world degrees works, so a guide can be a hand-drawn
//! list of places to fix, a source map traced against, or anything else.
//!
//! Guides are loaded from `<map folder>/guides/*.geojson` when a map is opened,
//! and more can be added from anywhere with "Add GeoJSON…". Nothing is ever
//! written back: toggling a guide, filtering it, or removing it never touches
//! the map.
//!
//! A feature can carry these properties, all optional:
//!
//! - `name`: what to call it in the list and tooltip.
//! - `note`: why it is here.
//! - `priority`: 1 (most urgent) to 3, which picks the outline colour.
//! - `state` and `country`: where it is, shown in the list and searchable.
//! - `hex`: a province's colour, so clicking the feature in the list selects
//!   that province.
//! - `population_2016` and `peoples`: shown in the tooltip when present.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// Where a map folder keeps its guides.
pub const GUIDES_DIRECTORY: &str = "guides";

/// Priorities run from 1, most urgent, to this.
pub const LOWEST_PRIORITY: u8 = 3;

/// One outlined area.
#[derive(Debug, Clone, PartialEq)]
pub struct GuideFeature {
    pub name: String,
    pub note: String,
    pub priority: u8,
    /// The province this outlines, when it outlines one.
    pub hex: Option<String>,
    /// The state key and country tag, when the file gives them.
    pub state: String,
    pub country: String,
    /// Lowercased name, state, country and note, which a search matches against.
    haystack: String,
    pub population: Option<u64>,
    pub peoples: Option<String>,
    /// Closed rings in world degrees, `[lon, lat]`. Together they are the
    /// feature's area under the even-odd rule, so a ring inside another is a
    /// hole. The closing point is not repeated.
    pub rings: Vec<Vec<[f32; 2]>>,
    /// `[min lon, min lat, max lon, max lat]`.
    pub bounds: [f32; 4],
}

impl GuideFeature {
    /// Whether a world point is inside the feature.
    pub fn contains(&self, lon: f32, lat: f32) -> bool {
        let [min_lon, min_lat, max_lon, max_lat] = self.bounds;
        if lon < min_lon || lon > max_lon || lat < min_lat || lat > max_lat {
            return false;
        }
        let mut crossings = 0;
        for ring in &self.rings {
            let mut previous = ring[ring.len() - 1];
            for &current in ring {
                if (current[1] > lat) != (previous[1] > lat)
                    && lon
                        < (previous[0] - current[0]) * (lat - current[1])
                            / (previous[1] - current[1])
                            + current[0]
                {
                    crossings += 1;
                }
                previous = current;
            }
        }
        crossings % 2 == 1
    }
}

/// A named collection of outlines the editor can show or hide.
#[derive(Debug, Clone)]
pub struct GuideLayer {
    pub name: String,
    /// The file it came from, for reloading.
    pub path: Option<PathBuf>,
    pub features: Vec<GuideFeature>,
    pub enabled: bool,
    pub opacity: f32,
    /// Which priorities are drawn and listed, indexed from priority 1.
    pub show_priority: [bool; LOWEST_PRIORITY as usize],
    /// Only areas whose name, state, country or note contain this text, once
    /// lowercased, are shown and listed. Empty shows them all.
    pub filter: String,
}

impl GuideLayer {
    pub fn shows(&self, feature: &GuideFeature) -> bool {
        self.show_priority[usize::from(feature.priority.clamp(1, LOWEST_PRIORITY)) - 1]
            && (self.filter.is_empty()
                || feature
                    .haystack
                    .contains(&self.filter.trim().to_lowercase()))
    }

    /// How many features of each priority the layer holds.
    pub fn counts(&self) -> [usize; LOWEST_PRIORITY as usize] {
        let mut counts = [0; LOWEST_PRIORITY as usize];
        for feature in &self.features {
            counts[usize::from(feature.priority.clamp(1, LOWEST_PRIORITY)) - 1] += 1;
        }
        counts
    }

    /// The first shown feature under a world point. Features are listed most
    /// urgent first, so where two overlap the more urgent one wins.
    pub fn feature_at(&self, lon: f32, lat: f32) -> Option<usize> {
        self.features
            .iter()
            .position(|feature| self.shows(feature) && feature.contains(lon, lat))
    }
}

/// Everything the editor knows about guides.
#[derive(Debug, Default)]
pub struct Guides {
    pub layers: Vec<GuideLayer>,
    /// A feature to bring into view on the next frame, as `(layer, feature)`.
    pub focus: Option<(usize, usize)>,
    /// The feature picked in the list, drawn heavier.
    pub picked: Option<(usize, usize)>,
}

impl Guides {
    /// Loads every `.geojson` in `<map>/guides/`, in name order. A file that
    /// cannot be read is skipped and reported, so one bad guide does not hide
    /// the others.
    pub fn load(map_dir: &Path) -> (Self, Vec<String>) {
        let mut guides = Guides::default();
        let mut problems = Vec::new();
        let directory = map_dir.join(GUIDES_DIRECTORY);
        let Ok(entries) = std::fs::read_dir(&directory) else {
            return (guides, problems);
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("geojson"))
            })
            .collect();
        paths.sort();
        for path in paths {
            match load_file(&path) {
                Ok(layer) => guides.layers.push(layer),
                Err(error) => problems.push(format!("{}: {error:#}", path.display())),
            }
        }
        (guides, problems)
    }

    /// Adds a layer from a file, replacing one already loaded from it.
    pub fn add_file(&mut self, path: &Path) -> Result<()> {
        let layer = load_file(path)?;
        match self
            .layers
            .iter_mut()
            .find(|existing| existing.path.as_deref() == Some(path))
        {
            Some(existing) => *existing = layer,
            None => self.layers.push(layer),
        }
        Ok(())
    }

    /// Re-reads a layer's file, keeping whether it was shown.
    pub fn reload(&mut self, index: usize) -> Result<()> {
        let Some(path) = self.layers.get(index).and_then(|layer| layer.path.clone()) else {
            bail!("this guide did not come from a file");
        };
        let fresh = load_file(&path)?;
        let layer = &mut self.layers[index];
        let (enabled, opacity, show) = (layer.enabled, layer.opacity, layer.show_priority);
        let filter = std::mem::take(&mut layer.filter);
        *layer = fresh;
        layer.filter = filter;
        layer.enabled = enabled;
        layer.opacity = opacity;
        layer.show_priority = show;
        Ok(())
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.layers.len() {
            self.layers.remove(index);
        }
        self.focus = None;
        self.picked = None;
    }
}

fn load_file(path: &Path) -> Result<GuideLayer> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let fallback = path.file_stem().map_or_else(
        || "Guide".to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let mut layer = parse(&text, &fallback)?;
    layer.path = Some(path.to_path_buf());
    Ok(layer)
}

/// Reads GeoJSON text: a `FeatureCollection`, a single `Feature`, or a bare
/// `Polygon` or `MultiPolygon`. Points and lines are ignored, since a guide is
/// about areas; a file with no area in it is an error rather than an empty layer.
pub fn parse(text: &str, fallback_name: &str) -> Result<GuideLayer> {
    let document: Value = serde_json::from_str(text).context("this is not valid JSON")?;
    let name = document
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback_name)
        .to_owned();

    let mut features = Vec::new();
    match document.get("type").and_then(Value::as_str) {
        Some("FeatureCollection") => {
            for item in document
                .get("features")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice)
            {
                features.extend(feature_from(item));
            }
        }
        Some("Feature") => features.extend(feature_from(&document)),
        Some("Polygon" | "MultiPolygon") => {
            let wrapped = serde_json::json!({"type": "Feature", "geometry": document});
            features.extend(feature_from(&wrapped));
        }
        _ => bail!("expected a GeoJSON FeatureCollection, Feature, Polygon or MultiPolygon"),
    }
    if features.is_empty() {
        bail!("no polygons found in it");
    }
    Ok(GuideLayer {
        name,
        path: None,
        features,
        enabled: true,
        opacity: 0.9,
        show_priority: [true; LOWEST_PRIORITY as usize],
        filter: String::new(),
    })
}

fn feature_from(item: &Value) -> Option<GuideFeature> {
    let geometry = item.get("geometry")?;
    let coordinates = geometry.get("coordinates")?;
    let polygons: Vec<&Value> = match geometry.get("type")?.as_str()? {
        "Polygon" => vec![coordinates],
        "MultiPolygon" => coordinates.as_array()?.iter().collect(),
        _ => return None,
    };

    let mut rings = Vec::new();
    for polygon in polygons {
        for ring in polygon.as_array()? {
            let mut points: Vec<[f32; 2]> = ring
                .as_array()?
                .iter()
                .filter_map(|point| {
                    let point = point.as_array()?;
                    Some([
                        point.first()?.as_f64()? as f32,
                        point.get(1)?.as_f64()? as f32,
                    ])
                })
                .collect();
            // GeoJSON repeats the first point to close a ring; the editor
            // closes it itself.
            if points.len() > 1 && points.first() == points.last() {
                points.pop();
            }
            if points.len() >= 3 {
                rings.push(points);
            }
        }
    }
    if rings.is_empty() {
        return None;
    }

    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for point in rings.iter().flatten() {
        bounds[0] = bounds[0].min(point[0]);
        bounds[1] = bounds[1].min(point[1]);
        bounds[2] = bounds[2].max(point[0]);
        bounds[3] = bounds[3].max(point[1]);
    }

    let properties = item.get("properties");
    let text = |key: &str| {
        properties
            .and_then(|properties| properties.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let priority = properties
        .and_then(|properties| properties.get("priority"))
        .and_then(Value::as_u64)
        .map_or(2, |priority| {
            priority.clamp(1, u64::from(LOWEST_PRIORITY)) as u8
        });
    let name = text("name").unwrap_or_else(|| "Unnamed area".to_owned());
    let note = text("note").unwrap_or_default();
    let (state, country) = (
        text("state").unwrap_or_default(),
        text("country").unwrap_or_default(),
    );
    Some(GuideFeature {
        haystack: format!("{name} {state} {country} {note}").to_lowercase(),
        name,
        note,
        state,
        country,
        priority,
        hex: text("hex"),
        population: properties
            .and_then(|properties| properties.get("population_2016"))
            .and_then(Value::as_u64),
        peoples: text("peoples"),
        rings,
        bounds,
    })
}

/// World degrees to image pixels, for a raster that covers the whole world.
pub fn world_to_image(lon: f32, lat: f32, width: f32, height: f32) -> [f32; 2] {
    [(lon + 180.0) / 360.0 * width, (90.0 - lat) / 180.0 * height]
}

/// Image pixels to world degrees.
pub fn image_to_world(x: f32, y: f32, width: f32, height: f32) -> [f32; 2] {
    [x / width * 360.0 - 180.0, 90.0 - y / height * 180.0]
}

/// The outline colour for a priority: red, orange, yellow.
pub fn priority_color(priority: u8) -> [u8; 3] {
    match priority {
        1 => [235, 64, 52],
        2 => [245, 150, 30],
        _ => [240, 205, 50],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE_WITH_HOLE: &str = r#"{
        "type": "FeatureCollection",
        "name": "Test guide",
        "features": [{
            "type": "Feature",
            "properties": {"name": "Donut", "priority": 1, "note": "has a hole", "hex": "AABBCC",
                           "population_2016": 1234, "peoples": "a 50%"},
            "geometry": {"type": "Polygon", "coordinates": [
                [[0,0],[10,0],[10,10],[0,10],[0,0]],
                [[4,4],[4,6],[6,6],[6,4],[4,4]]
            ]}
        }]
    }"#;

    #[test]
    fn reads_a_feature_collection_with_properties() {
        let layer = parse(SQUARE_WITH_HOLE, "fallback").unwrap();
        assert_eq!(layer.name, "Test guide");
        assert_eq!(layer.features.len(), 1);
        let feature = &layer.features[0];
        assert_eq!(feature.name, "Donut");
        assert_eq!(feature.priority, 1);
        assert_eq!(feature.hex.as_deref(), Some("AABBCC"));
        assert_eq!(feature.population, Some(1234));
        assert_eq!(feature.peoples.as_deref(), Some("a 50%"));
        assert_eq!(feature.rings.len(), 2, "outer ring and hole");
        assert_eq!(
            feature.rings[0].len(),
            4,
            "the repeated closing point is dropped"
        );
        assert_eq!(feature.bounds, [0.0, 0.0, 10.0, 10.0]);
    }

    #[test]
    fn a_hole_is_outside_the_feature() {
        let feature = &parse(SQUARE_WITH_HOLE, "x").unwrap().features[0];
        assert!(feature.contains(1.0, 1.0));
        assert!(feature.contains(9.0, 5.0));
        assert!(!feature.contains(5.0, 5.0), "inside the hole");
        assert!(!feature.contains(11.0, 5.0), "outside altogether");
        assert!(!feature.contains(-1.0, -1.0));
    }

    #[test]
    fn reads_bare_geometries_and_multipolygons() {
        let bare = r#"{"type":"Polygon","coordinates":[[[0,0],[2,0],[2,2],[0,2],[0,0]]]}"#;
        let layer = parse(bare, "bare").unwrap();
        assert_eq!(
            layer.name, "bare",
            "no name in the file falls back to the file's"
        );
        assert_eq!(layer.features[0].name, "Unnamed area");
        assert_eq!(
            layer.features[0].priority, 2,
            "priority defaults to the middle"
        );

        let multi = r#"{"type":"Feature","properties":{},"geometry":{"type":"MultiPolygon","coordinates":[
            [[[0,0],[1,0],[1,1],[0,1],[0,0]]],
            [[[5,5],[6,5],[6,6],[5,6],[5,5]]]]}}"#;
        let feature = &parse(multi, "m").unwrap().features[0];
        assert_eq!(feature.rings.len(), 2);
        assert!(feature.contains(0.5, 0.5));
        assert!(feature.contains(5.5, 5.5));
        assert!(!feature.contains(3.0, 3.0));
    }

    #[test]
    fn points_lines_and_nonsense_are_refused_or_skipped() {
        assert!(parse("not json", "x").is_err());
        assert!(parse(r#"{"type":"Point","coordinates":[1,2]}"#, "x").is_err());
        let only_a_point = r#"{"type":"FeatureCollection","features":[
            {"type":"Feature","properties":{},"geometry":{"type":"Point","coordinates":[1,2]}}]}"#;
        assert!(parse(only_a_point, "x").is_err(), "no area means no layer");
        let mixed = r#"{"type":"FeatureCollection","features":[
            {"type":"Feature","properties":{},"geometry":{"type":"Point","coordinates":[1,2]}},
            {"type":"Feature","properties":{"priority":9},"geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}}]}"#;
        let layer = parse(mixed, "x").unwrap();
        assert_eq!(
            layer.features.len(),
            1,
            "the point is skipped, the polygon kept"
        );
        assert_eq!(
            layer.features[0].priority, LOWEST_PRIORITY,
            "priority is clamped"
        );
    }

    #[test]
    fn priorities_can_be_hidden_and_overlaps_go_to_the_more_urgent() {
        let text = r#"{"type":"FeatureCollection","features":[
            {"type":"Feature","properties":{"name":"urgent","priority":1},"geometry":{"type":"Polygon","coordinates":[[[0,0],[4,0],[4,4],[0,4],[0,0]]]}},
            {"type":"Feature","properties":{"name":"later","priority":3},"geometry":{"type":"Polygon","coordinates":[[[2,2],[6,2],[6,6],[2,6],[2,2]]]}}]}"#;
        let mut layer = parse(text, "x").unwrap();
        assert_eq!(layer.counts(), [1, 0, 1]);
        assert_eq!(
            layer.feature_at(3.0, 3.0),
            Some(0),
            "both overlap, urgent wins"
        );
        assert_eq!(layer.feature_at(5.0, 5.0), Some(1));
        layer.show_priority[0] = false;
        assert_eq!(
            layer.feature_at(3.0, 3.0),
            Some(1),
            "a hidden priority is not hit"
        );
        assert_eq!(layer.feature_at(1.0, 1.0), None);
    }

    #[test]
    fn a_search_narrows_what_is_shown_and_hit() {
        let text = r#"{"type":"FeatureCollection","features":[
            {"type":"Feature","properties":{"name":"Hanoi","state":"vnm_ha_noi","country":"VNM","note":"capital"},"geometry":{"type":"Polygon","coordinates":[[[0,0],[4,0],[4,4],[0,4],[0,0]]]}},
            {"type":"Feature","properties":{"name":"Paris","state":"fra_ile","country":"FRA"},"geometry":{"type":"Polygon","coordinates":[[[10,0],[14,0],[14,4],[10,4],[10,0]]]}}]}"#;
        let mut layer = parse(text, "x").unwrap();
        assert_eq!(layer.feature_at(12.0, 2.0), Some(1));
        layer.filter = "VNM".to_owned();
        assert_eq!(layer.feature_at(12.0, 2.0), None, "Paris is filtered out");
        assert_eq!(layer.feature_at(2.0, 2.0), Some(0));
        layer.filter = "  capital ".to_owned();
        assert_eq!(
            layer.feature_at(2.0, 2.0),
            Some(0),
            "notes and spaces are fine"
        );
        layer.filter = "nowhere".to_owned();
        assert_eq!(layer.feature_at(2.0, 2.0), None);
    }

    #[test]
    fn world_and_image_coordinates_round_trip() {
        let (w, h) = (8192.0, 4096.0);
        assert_eq!(world_to_image(-180.0, 90.0, w, h), [0.0, 0.0]);
        assert_eq!(world_to_image(180.0, -90.0, w, h), [w, h]);
        let [x, y] = world_to_image(-98.5, 39.8, w, h);
        let [lon, lat] = image_to_world(x, y, w, h);
        assert!((lon + 98.5).abs() < 1e-3 && (lat - 39.8).abs() < 1e-3);
    }

    #[test]
    fn a_map_folder_loads_its_guides_directory_and_skips_the_bad_ones() {
        let directory = std::env::temp_dir().join(format!("moc-guides-{}", std::process::id()));
        let guides = directory.join(GUIDES_DIRECTORY);
        std::fs::create_dir_all(&guides).unwrap();
        std::fs::write(guides.join("b_good.geojson"), SQUARE_WITH_HOLE).unwrap();
        std::fs::write(guides.join("a_bad.geojson"), "{ nope").unwrap();
        std::fs::write(guides.join("notes.txt"), "ignored").unwrap();
        let (loaded, problems) = Guides::load(&directory);
        assert_eq!(loaded.layers.len(), 1);
        assert_eq!(loaded.layers[0].name, "Test guide");
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("a_bad.geojson"));

        // A map with no guides folder is simply without guides.
        let (none, none_problems) = Guides::load(&directory.join("missing"));
        assert!(none.layers.is_empty() && none_problems.is_empty());

        // Reloading keeps what the person had toggled.
        let mut loaded = loaded;
        loaded.layers[0].enabled = false;
        loaded.layers[0].opacity = 0.3;
        loaded.layers[0].show_priority[1] = false;
        loaded.reload(0).unwrap();
        assert!(!loaded.layers[0].enabled);
        assert_eq!(loaded.layers[0].opacity, 0.3);
        assert!(!loaded.layers[0].show_priority[1]);

        // Adding the same file again replaces it instead of duplicating.
        loaded.add_file(&guides.join("b_good.geojson")).unwrap();
        assert_eq!(loaded.layers.len(), 1);
        std::fs::remove_dir_all(&directory).unwrap();
    }

    /// The shipped split guide must agree with the shipped map, or the editor
    /// would point at provinces that are not there.
    #[test]
    fn the_shipped_split_guide_points_at_real_provinces() {
        let map = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/map");
        let (loaded, problems) = Guides::load(&map);
        assert!(problems.is_empty(), "{problems:?}");
        let layer = loaded
            .layers
            .iter()
            .find(|layer| layer.name.contains("split"))
            .expect("assets/map/guides/split_guide.geojson ships with the map");
        let counts = layer.counts();
        assert!(
            counts[0] >= 50 && counts[1] >= 200 && counts[2] >= 200,
            "every priority is well filled across the world: {counts:?}"
        );
        assert!(layer.features.len() > 800, "the guide covers the world");

        let mut known = std::collections::HashSet::new();
        for row in csv::Reader::from_path(map.join("provinces.csv"))
            .unwrap()
            .records()
        {
            known.insert(row.unwrap()[0].to_uppercase());
        }
        for feature in &layer.features {
            let hex = feature
                .hex
                .as_deref()
                .expect("every split feature names its province");
            assert!(
                known.contains(&hex.to_uppercase()),
                "{} ({hex}) is not a province",
                feature.name
            );
            assert!(
                !feature.note.is_empty(),
                "{} says why it needs splitting",
                feature.name
            );
            for [lon, lat] in feature.rings.iter().flatten() {
                assert!((-180.0..=180.0).contains(lon) && (-90.0..=90.0).contains(lat));
            }
        }
        // The rest of the world is in it too, with Minh Hóa's province on top.
        assert!(
            layer.feature_at(139.69, 35.69).is_some(),
            "Tokyo is flagged"
        );
        let minh_hoa = &layer.features[layer
            .feature_at(105.75, 17.85)
            .expect("Quảng Bình is flagged")];
        assert_eq!(minh_hoa.priority, 1);
        assert!(minh_hoa.note.contains("Minh Hóa"), "{}", minh_hoa.note);
        assert_eq!(minh_hoa.country, "VNM");
        // Outlines are in the United States.
        assert!(
            layer.feature_at(-118.24, 34.05).is_some(),
            "Los Angeles is flagged"
        );
        assert!(
            layer.feature_at(-73.98, 40.75).is_some(),
            "Manhattan is flagged"
        );
    }
}
