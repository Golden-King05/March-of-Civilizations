//! Loading map features from external geometry sources.
//!
//! The base world map comes from Natural Earth's 1:10m admin-0 countries layer,
//! which is public domain. [`FeatureSource`] is the abstraction that keeps that
//! choice replaceable: an OpenStreetMap extract for a region needing finer
//! detail becomes a second implementation, not a rewrite of the pipeline.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::geometry::{Feature, FeatureAttributes, LonLat, Polygon, Polyline, Ring};

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("could not read map source `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse map source `{path}`: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("map source `{path}` contains no usable geometry")]
    Empty { path: PathBuf },
}

type Result<T> = std::result::Result<T, SourceError>;

/// Anything that can supply map features in unprojected degrees.
pub trait FeatureSource {
    /// Human-readable description of where the geometry came from, for logs
    /// and for the attribution the data licence expects.
    fn describe(&self) -> String;

    fn load(&self) -> Result<Vec<Feature>>;
}

/// Reads features from a GeoJSON `FeatureCollection`.
///
/// Property names are configurable because GeoJSON says nothing about them:
/// Natural Earth uses `ADM0_A3` and `NAME`, another extract will use something
/// else, and that difference should be configuration rather than code.
#[derive(Debug, Clone)]
pub struct GeoJsonSource {
    path: PathBuf,
    /// Property holding a stable identifier, e.g. a three-letter country code.
    pub id_property: String,
    /// Property holding the display name.
    pub name_property: String,
    pub population_property: Option<String>,
    pub continent_property: Option<String>,
}

impl GeoJsonSource {
    /// A source configured for Natural Earth's admin-0 countries layer.
    pub fn natural_earth_countries(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            id_property: "ADM0_A3".to_owned(),
            name_property: "NAME".to_owned(),
            population_property: Some("POP_EST".to_owned()),
            continent_property: Some("CONTINENT".to_owned()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl FeatureSource for GeoJsonSource {
    fn describe(&self) -> String {
        format!("GeoJSON `{}`", self.path.display())
    }

    fn load(&self) -> Result<Vec<Feature>> {
        let bytes = std::fs::read(&self.path).map_err(|source| SourceError::Io {
            path: self.path.clone(),
            source,
        })?;
        let collection: GeoJsonFeatureCollection =
            serde_json::from_slice(&bytes).map_err(|source| SourceError::Parse {
                path: self.path.clone(),
                source,
            })?;

        let mut features = Vec::with_capacity(collection.features.len());
        for (index, raw) in collection.features.into_iter().enumerate() {
            let Some(geometry) = raw.geometry else {
                continue;
            };
            let (polygons, polylines) = geometry.read(index);
            if polygons.is_empty() && polylines.is_empty() {
                continue;
            }
            features.push(Feature {
                attributes: self.read_attributes(&raw.properties, index),
                polygons,
                polylines,
            });
        }

        if features.is_empty() {
            return Err(SourceError::Empty {
                path: self.path.clone(),
            });
        }
        Ok(features)
    }
}

impl GeoJsonSource {
    fn read_attributes(
        &self,
        properties: &serde_json::Map<String, serde_json::Value>,
        index: usize,
    ) -> FeatureAttributes {
        let name = properties
            .get(&self.name_property)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Unnamed feature {index}"));

        // Natural Earth writes `-99` into code fields for entities without an
        // assigned code. Treating that as a real identifier would collide every
        // such entity into one, so it is filtered out here at the source.
        let id = properties
            .get(&self.id_property)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty() && !value.starts_with('-'))
            .map(str::to_owned);

        let population = self
            .population_property
            .as_ref()
            .and_then(|key| properties.get(key))
            .and_then(read_population);

        let continent = self
            .continent_property
            .as_ref()
            .and_then(|key| properties.get(key))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);

        FeatureAttributes {
            id,
            name,
            population,
            continent,
        }
    }
}

/// Reads a population that sources variously encode as an integer, a float or
/// a string, rejecting negatives used as "unknown" markers.
fn read_population(value: &serde_json::Value) -> Option<u64> {
    match value {
        serde_json::Value::Number(number) => {
            if let Some(unsigned) = number.as_u64() {
                Some(unsigned)
            } else {
                let float = number.as_f64()?;
                (float.is_finite() && float >= 0.0).then_some(float as u64)
            }
        }
        serde_json::Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

#[derive(Deserialize)]
struct GeoJsonFeatureCollection {
    #[serde(default)]
    features: Vec<GeoJsonFeature>,
}

#[derive(Deserialize)]
struct GeoJsonFeature {
    #[serde(default)]
    properties: serde_json::Map<String, serde_json::Value>,
    geometry: Option<GeoJsonGeometry>,
}

/// Geometry is kept as a raw type tag plus untyped coordinates so that an
/// unexpected geometry type is skipped rather than failing the whole load.
#[derive(Deserialize)]
struct GeoJsonGeometry {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    coordinates: serde_json::Value,
}

impl GeoJsonGeometry {
    /// Splits the geometry into areas and lines, returning whichever the
    /// geometry type actually carries and an empty vector for the other.
    fn read(self, index: usize) -> (Vec<Polygon>, Vec<Polyline>) {
        match self.kind.as_str() {
            "Polygon" => (
                read_polygon(&self.coordinates).into_iter().collect(),
                Vec::new(),
            ),
            "MultiPolygon" => (
                self.coordinates
                    .as_array()
                    .map(|polygons| polygons.iter().filter_map(read_polygon).collect())
                    .unwrap_or_default(),
                Vec::new(),
            ),
            "LineString" => (
                Vec::new(),
                read_polyline(&self.coordinates).into_iter().collect(),
            ),
            "MultiLineString" => (
                Vec::new(),
                self.coordinates
                    .as_array()
                    .map(|lines| lines.iter().filter_map(read_polyline).collect())
                    .unwrap_or_default(),
            ),
            other => {
                log::debug!("feature {index}: skipping unsupported geometry type `{other}`");
                (Vec::new(), Vec::new())
            }
        }
    }
}

/// Reads a GeoJSON line: a flat array of positions.
///
/// Two points is the minimum that draws anything, so a one-point line is
/// dropped the same way a polygon with too few points to have area is.
fn read_polyline(value: &serde_json::Value) -> Option<Polyline> {
    let points: Polyline = value.as_array()?.iter().filter_map(read_position).collect();
    (points.len() >= 2).then_some(points)
}

/// Reads a GeoJSON polygon: an array of rings, the first being the exterior.
fn read_polygon(value: &serde_json::Value) -> Option<Polygon> {
    let rings = value.as_array()?;
    let mut iter = rings.iter().filter_map(read_ring);
    let exterior = iter.next()?;
    // A ring with fewer than three points has no area and cannot be
    // tessellated; dropping it here keeps the tessellator's input valid.
    if exterior.len() < 3 {
        return None;
    }
    let holes = iter.filter(|ring| ring.len() >= 3).collect();
    Some(Polygon { exterior, holes })
}

fn read_ring(value: &serde_json::Value) -> Option<Ring> {
    let points = value.as_array()?;
    Some(points.iter().filter_map(read_position).collect())
}

/// Reads one position, tolerating the optional third (elevation) element that
/// the GeoJSON spec allows.
fn read_position(value: &serde_json::Value) -> Option<LonLat> {
    let parts = value.as_array()?;
    let lon = parts.first()?.as_f64()?;
    let lat = parts.get(1)?.as_f64()?;
    (lon.is_finite() && lat.is_finite()).then_some([lon, lat])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_temp(label: &str, contents: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "moc-geo-{label}-{}-{:?}.geojson",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(contents.as_bytes()).unwrap();
        path
    }

    const SQUARE: &str = r#"{
      "type": "FeatureCollection",
      "features": [
        {
          "type": "Feature",
          "properties": {"ADM0_A3": "usa", "NAME": "Testland", "POP_EST": 1234, "CONTINENT": "Testia"},
          "geometry": {
            "type": "Polygon",
            "coordinates": [
              [[0,0],[10,0],[10,10],[0,10],[0,0]],
              [[2,2],[4,2],[4,4],[2,4],[2,2]]
            ]
          }
        }
      ]
    }"#;

    #[test]
    fn reads_polygons_holes_and_attributes() {
        let path = write_temp("square", SQUARE);
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features.len(), 1);

        let feature = &features[0];
        assert_eq!(feature.attributes.id.as_deref(), Some("usa"));
        assert_eq!(feature.attributes.name, "Testland");
        assert_eq!(feature.attributes.population, Some(1234));
        assert_eq!(feature.attributes.continent.as_deref(), Some("Testia"));
        assert_eq!(feature.polygons.len(), 1);
        assert_eq!(feature.polygons[0].holes.len(), 1, "hole must be preserved");

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn multipolygons_become_several_polygons() {
        let path = write_temp(
            "multi",
            r#"{"type":"FeatureCollection","features":[{"type":"Feature",
               "properties":{"NAME":"Archipelago"},
               "geometry":{"type":"MultiPolygon","coordinates":[
                 [[[0,0],[1,0],[1,1],[0,0]]],
                 [[[5,5],[6,5],[6,6],[5,5]]]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features[0].polygons.len(), 2);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn placeholder_codes_are_not_treated_as_identifiers() {
        // Natural Earth's `-99` marks "no assigned code"; if it survived, every
        // such entity would collapse onto a single country tag.
        let path = write_temp(
            "placeholder",
            r#"{"type":"FeatureCollection","features":[{"type":"Feature",
               "properties":{"ADM0_A3":"-99","NAME":"Disputed"},
               "geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features[0].attributes.id, None);
        assert_eq!(features[0].attributes.name, "Disputed");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn degenerate_and_unsupported_geometry_is_skipped_not_fatal() {
        let path = write_temp(
            "degenerate",
            r#"{"type":"FeatureCollection","features":[
               {"type":"Feature","properties":{"NAME":"Point"},
                "geometry":{"type":"Point","coordinates":[0,0]}},
               {"type":"Feature","properties":{"NAME":"Sliver"},
                "geometry":{"type":"Polygon","coordinates":[[[0,0],[1,1]]]}},
               {"type":"Feature","properties":{"NAME":"NoGeometry"},"geometry":null},
               {"type":"Feature","properties":{"NAME":"Good"},
                "geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features.len(), 1, "only the valid polygon should survive");
        assert_eq!(features[0].attributes.name, "Good");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn three_element_positions_keep_lon_and_lat() {
        let path = write_temp(
            "elevation",
            r#"{"type":"FeatureCollection","features":[{"type":"Feature",
               "properties":{"NAME":"Elevated"},
               "geometry":{"type":"Polygon","coordinates":[[[0,0,100],[1,0,50],[1,1,25],[0,0,100]]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features[0].polygons[0].exterior[0], [0.0, 0.0]);
        assert_eq!(features[0].polygons[0].exterior[1], [1.0, 0.0]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_line_string_is_read_as_a_polyline() {
        let path = write_temp(
            "river",
            r#"{"type":"FeatureCollection","features":[{"type":"Feature",
               "properties":{"NAME":"Wabash"},
               "geometry":{"type":"LineString","coordinates":[[0,0],[1,1],[2,3]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features[0].attributes.name, "Wabash");
        assert!(
            features[0].polygons.is_empty(),
            "a line is not an area and must not become one"
        );
        assert_eq!(
            features[0].polylines,
            vec![vec![[0.0, 0.0], [1.0, 1.0], [2.0, 3.0]]]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_multi_line_string_becomes_one_polyline_per_branch() {
        // A river broken into pieces where it crosses a lake is one feature
        // with several paths, and all of them have to survive.
        let path = write_temp(
            "branches",
            r#"{"type":"FeatureCollection","features":[{"type":"Feature",
               "properties":{"NAME":"Nile"},
               "geometry":{"type":"MultiLineString","coordinates":[
                   [[0,0],[1,1]],
                   [[5,5],[6,6],[7,7]]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features[0].polylines.len(), 2);
        assert_eq!(features[0].polylines[1].len(), 3);
        assert_eq!(features[0].point_count(), 5);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_single_point_line_is_dropped() {
        // Two points is the least that draws anything; one point is a stray
        // vertex, and letting it through would put a zero-length segment in
        // the render buffer.
        let path = write_temp(
            "stub",
            r#"{"type":"FeatureCollection","features":[
               {"type":"Feature","properties":{"NAME":"Stub"},
                "geometry":{"type":"LineString","coordinates":[[0,0]]}},
               {"type":"Feature","properties":{"NAME":"Real"},
                "geometry":{"type":"LineString","coordinates":[[0,0],[1,1]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features.len(), 1);
        assert_eq!(features[0].attributes.name, "Real");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn areas_and_lines_load_from_one_mixed_collection() {
        // The water layer is exactly this: lakes are areas, rivers are lines,
        // and they arrive together in one file.
        let path = write_temp(
            "mixed",
            r#"{"type":"FeatureCollection","features":[
               {"type":"Feature","properties":{"NAME":"Lake Erie"},
                "geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}},
               {"type":"Feature","properties":{"NAME":"Maumee"},
                "geometry":{"type":"LineString","coordinates":[[0,0],[1,1]]}}]}"#,
        );
        let features = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap();
        assert_eq!(features.len(), 2);
        assert!(!features[0].polygons.is_empty() && features[0].polylines.is_empty());
        assert!(features[1].polygons.is_empty() && !features[1].polylines.is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn population_is_read_from_ints_floats_and_strings() {
        assert_eq!(read_population(&serde_json::json!(1234)), Some(1234));
        assert_eq!(read_population(&serde_json::json!(1234.9)), Some(1234));
        assert_eq!(read_population(&serde_json::json!("5000")), Some(5000));
        assert_eq!(read_population(&serde_json::json!(-1)), None);
        assert_eq!(read_population(&serde_json::json!(null)), None);
    }

    #[test]
    fn missing_and_malformed_files_report_which_file_failed() {
        let missing = PathBuf::from("/definitely/not/here.geojson");
        let error = GeoJsonSource::natural_earth_countries(&missing)
            .load()
            .unwrap_err();
        assert!(matches!(error, SourceError::Io { .. }));
        assert!(error.to_string().contains("here.geojson"));

        let path = write_temp("broken", "{ not json");
        let error = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap_err();
        assert!(matches!(error, SourceError::Parse { .. }));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_collection_with_no_usable_geometry_is_an_error() {
        let path = write_temp("empty", r#"{"type":"FeatureCollection","features":[]}"#);
        let error = GeoJsonSource::natural_earth_countries(&path)
            .load()
            .unwrap_err();
        assert!(matches!(error, SourceError::Empty { .. }));
        std::fs::remove_file(path).unwrap();
    }
}
