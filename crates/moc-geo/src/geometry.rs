//! Source-independent geometry types.
//!
//! Everything upstream of projection speaks in these types, in unprojected
//! WGS84 degrees. That is the seam that lets a second source — an OpenStreetMap
//! extract for a region that needs more detail than Natural Earth carries — be
//! added without touching projection, tessellation or rendering.

/// A longitude/latitude pair in degrees, as stored in the source data.
pub type LonLat = [f64; 2];

/// A closed ring of points. The first and last point may or may not be
/// repeated depending on the source; consumers must not rely on either.
pub type Ring = Vec<LonLat>;

/// An open path of points, which unlike a [`Ring`] does not close back on
/// itself. A river centreline is the motivating case: it has a source and a
/// mouth, and joining the two would be nonsense.
pub type Polyline = Vec<LonLat>;

/// A polygon with one outer ring and any number of holes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Polygon {
    pub exterior: Ring,
    /// Interior rings — lakes, enclaves — cut out of the exterior.
    pub holes: Vec<Ring>,
}

impl Polygon {
    /// Total point count across the exterior and all holes.
    pub fn point_count(&self) -> usize {
        self.exterior.len() + self.holes.iter().map(Vec::len).sum::<usize>()
    }
}

/// Attributes carried alongside a feature's geometry.
///
/// A deliberately small, source-neutral subset: each supported source maps its
/// own field names onto these, so nothing downstream depends on Natural
/// Earth's particular property names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FeatureAttributes {
    /// Source-assigned identifier, such as a three-letter country code.
    /// `None` when the source has no usable code for this feature.
    pub id: Option<String>,
    pub name: String,
    pub population: Option<u64>,
    pub continent: Option<String>,
}

/// One map feature — for the base map, one country — and its geometry.
///
/// The two geometry fields are alternatives rather than a pair: an area feature
/// carries polygons and no polylines, a line feature the reverse. Both live on
/// one type so that a single source file may hold a mixture, which the water
/// layer does — lakes are areas and rivers are lines, but they are one layer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Feature {
    pub attributes: FeatureAttributes,
    /// A feature may be many disjoint polygons: islands, exclaves, archipelagos.
    pub polygons: Vec<Polygon>,
    /// A feature may be many disjoint paths: a river and its named branches, or
    /// one river broken into pieces where it crosses a lake.
    pub polylines: Vec<Polyline>,
}

impl Feature {
    /// Total point count across every polygon and polyline.
    pub fn point_count(&self) -> usize {
        self.polygons
            .iter()
            .map(Polygon::point_count)
            .sum::<usize>()
            + self.polylines.iter().map(Vec::len).sum::<usize>()
    }

    /// True when this feature has no geometry of either kind.
    pub fn is_empty(&self) -> bool {
        self.polygons.is_empty() && self.polylines.is_empty()
    }
}

/// An axis-aligned bounding box in projected world units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl Bounds {
    /// An empty box that grows to fit the first point added to it.
    pub const EMPTY: Bounds = Bounds {
        min: [f32::INFINITY; 2],
        max: [f32::NEG_INFINITY; 2],
    };

    pub fn from_points(points: impl IntoIterator<Item = [f32; 2]>) -> Self {
        let mut bounds = Self::EMPTY;
        for point in points {
            bounds.expand(point);
        }
        bounds
    }

    pub fn expand(&mut self, point: [f32; 2]) {
        self.min[0] = self.min[0].min(point[0]);
        self.min[1] = self.min[1].min(point[1]);
        self.max[0] = self.max[0].max(point[0]);
        self.max[1] = self.max[1].max(point[1]);
    }

    pub fn union(&mut self, other: Bounds) {
        if !other.is_empty() {
            self.expand(other.min);
            self.expand(other.max);
        }
    }

    /// True when nothing has been added, so `min`/`max` are meaningless.
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1]
    }

    pub fn center(&self) -> [f32; 2] {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
        ]
    }

    pub fn size(&self) -> [f32; 2] {
        [self.max[0] - self.min[0], self.max[1] - self.min[1]]
    }
}

impl Default for Bounds {
    fn default() -> Self {
        Self::EMPTY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_bounds_report_empty_and_absorb_the_first_point() {
        let mut bounds = Bounds::EMPTY;
        assert!(bounds.is_empty());
        bounds.expand([3.0, -1.0]);
        assert!(!bounds.is_empty());
        assert_eq!(bounds.min, [3.0, -1.0]);
        assert_eq!(bounds.max, [3.0, -1.0]);
    }

    #[test]
    fn bounds_fit_all_points() {
        let bounds = Bounds::from_points([[0.0, 0.0], [-4.0, 2.0], [1.0, -3.0]]);
        assert_eq!(bounds.min, [-4.0, -3.0]);
        assert_eq!(bounds.max, [1.0, 2.0]);
        assert_eq!(bounds.size(), [5.0, 5.0]);
        assert_eq!(bounds.center(), [-1.5, -0.5]);
    }

    #[test]
    fn union_with_an_empty_box_changes_nothing() {
        let mut bounds = Bounds::from_points([[0.0, 0.0], [2.0, 2.0]]);
        let before = bounds;
        bounds.union(Bounds::EMPTY);
        assert_eq!(bounds, before);
    }

    #[test]
    fn point_counts_include_holes() {
        let polygon = Polygon {
            exterior: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
            holes: vec![vec![[0.2, 0.2], [0.4, 0.2], [0.4, 0.4]]],
        };
        assert_eq!(polygon.point_count(), 6);
    }
}
