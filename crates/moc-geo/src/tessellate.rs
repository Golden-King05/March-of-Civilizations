//! Turns projected polygons into GPU-ready triangle meshes and border lines.
//!
//! This runs once at load. Every polygon in the source is ear-clipped into
//! triangles and appended to one shared vertex/index buffer, with each feature
//! recording the index range it owns. That layout means the whole map draws in
//! a single draw call, while any individual country can still be addressed —
//! recoloured, highlighted, picked — without re-uploading geometry.

use bytemuck::{Pod, Zeroable};

use crate::geometry::{Bounds, Feature, FeatureAttributes, Polygon, Ring};
use crate::projection::Projection;

/// One vertex of the land mesh.
///
/// The feature index is carried per-vertex so the fragment shader can look up
/// that feature's colour in a storage buffer. Recolouring a country — a border
/// change, a new map mode — is then a small buffer write rather than a mesh
/// rebuild.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct MapVertex {
    pub position: [f32; 2],
    pub feature: u32,
}

/// One border segment, expanded into a screen-space-width quad by the vertex
/// shader so that border thickness stays constant as the player zooms.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct BorderSegment {
    pub start: [f32; 2],
    pub end: [f32; 2],
}

/// A feature's slice of the shared mesh, plus what the UI needs to describe it.
#[derive(Debug, Clone, PartialEq)]
pub struct MapFeature {
    pub attributes: FeatureAttributes,
    /// Range into [`MapGeometry::indices`] covering this feature's triangles.
    pub index_range: std::ops::Range<u32>,
    /// Range into [`MapGeometry::borders`] covering this feature's own ring
    /// segments — its coastline and every border it shares with a neighbour.
    /// A caller matching up the shared edge between two adjacent features (to
    /// hide it, say) can scope the search to these two ranges rather than the
    /// whole world's segments.
    pub border_range: std::ops::Range<u32>,
    pub bounds: Bounds,
    /// Where a label for this feature should sit: the area-weighted centroid of
    /// its largest polygon, so a country is labelled on its mainland rather
    /// than in the sea between its islands.
    pub label_anchor: [f32; 2],
}

impl MapFeature {
    pub fn triangle_count(&self) -> u32 {
        (self.index_range.end - self.index_range.start) / 3
    }
}

/// The fully tessellated world, ready to upload to the GPU.
#[derive(Debug, Clone, Default)]
pub struct MapGeometry {
    pub vertices: Vec<MapVertex>,
    pub indices: Vec<u32>,
    pub borders: Vec<BorderSegment>,
    pub features: Vec<MapFeature>,
    /// Bounds covering every feature.
    pub bounds: Bounds,
}

impl MapGeometry {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// Projects and tessellates every feature into one mesh.
pub fn build(features: &[Feature], projection: &dyn Projection) -> MapGeometry {
    let estimated_points: usize = features.iter().map(Feature::point_count).sum();

    let mut geometry = MapGeometry {
        vertices: Vec::with_capacity(estimated_points),
        // Ear clipping of a simple polygon yields n-2 triangles, so roughly
        // three indices per point.
        indices: Vec::with_capacity(estimated_points * 3),
        borders: Vec::with_capacity(estimated_points),
        features: Vec::with_capacity(features.len()),
        bounds: Bounds::EMPTY,
    };

    for (index, feature) in features.iter().enumerate() {
        let feature_index = index as u32;
        let index_start = geometry.indices.len() as u32;
        let border_start = geometry.borders.len() as u32;
        let mut bounds = Bounds::EMPTY;
        let mut best_polygon: Option<(f64, [f32; 2])> = None;

        for polygon in &feature.polygons {
            let projected = project_polygon(polygon, projection);
            if projected.exterior.len() < 3 {
                continue;
            }

            for &point in &projected.exterior {
                bounds.expand(point);
            }
            geometry.borders.extend(ring_segments(&projected.exterior));
            for hole in &projected.holes {
                geometry.borders.extend(ring_segments(hole));
            }

            // Track the largest polygon by absolute area for the label anchor.
            let area = signed_area(&projected.exterior).abs();
            if best_polygon.is_none_or(|(best, _)| area > best) {
                best_polygon = Some((area, centroid(&projected.exterior)));
            }

            append_triangles(&mut geometry, &projected, feature_index);
        }

        let index_end = geometry.indices.len() as u32;
        if index_start == index_end {
            log::debug!(
                "feature `{}` produced no triangles and was dropped",
                feature.attributes.name
            );
            continue;
        }

        let border_end = geometry.borders.len() as u32;
        geometry.bounds.union(bounds);
        geometry.features.push(MapFeature {
            attributes: feature.attributes.clone(),
            index_range: index_start..index_end,
            border_range: border_start..border_end,
            bounds,
            label_anchor: best_polygon.map_or(bounds.center(), |(_, anchor)| anchor),
        });
    }

    geometry
}

/// A polygon after projection, with closing duplicate points removed.
struct ProjectedPolygon {
    exterior: Vec<[f32; 2]>,
    holes: Vec<Vec<[f32; 2]>>,
}

fn project_polygon(polygon: &Polygon, projection: &dyn Projection) -> ProjectedPolygon {
    ProjectedPolygon {
        exterior: project_ring(&polygon.exterior, projection),
        holes: polygon
            .holes
            .iter()
            .map(|hole| project_ring(hole, projection))
            .filter(|hole| hole.len() >= 3)
            .collect(),
    }
}

/// Projects a ring and drops the repeated closing point.
///
/// GeoJSON requires rings to repeat their first point at the end. Feeding that
/// duplicate to the tessellator produces zero-area triangles, so it is removed
/// here and the ring is treated as implicitly closed from this point on.
fn project_ring(ring: &Ring, projection: &dyn Projection) -> Vec<[f32; 2]> {
    let mut points: Vec<[f32; 2]> = ring
        .iter()
        .map(|&[lon, lat]| projection.project(lon, lat))
        .collect();
    while points.len() >= 2 && points.first() == points.last() {
        points.pop();
    }
    points
}

/// Ear-clips one polygon and appends the result to the shared buffers.
fn append_triangles(geometry: &mut MapGeometry, polygon: &ProjectedPolygon, feature_index: u32) {
    // earcutr wants one flat coordinate array with holes appended after the
    // exterior, plus the vertex index each hole starts at.
    let total_points = polygon.exterior.len() + polygon.holes.iter().map(Vec::len).sum::<usize>();
    let mut flat = Vec::with_capacity(total_points * 2);
    let mut hole_starts = Vec::with_capacity(polygon.holes.len());

    for &[x, y] in &polygon.exterior {
        flat.push(f64::from(x));
        flat.push(f64::from(y));
    }
    for hole in &polygon.holes {
        hole_starts.push(flat.len() / 2);
        for &[x, y] in hole {
            flat.push(f64::from(x));
            flat.push(f64::from(y));
        }
    }

    let triangles = match earcutr::earcut(&flat, &hole_starts, 2) {
        Ok(triangles) => triangles,
        Err(error) => {
            // A polygon the tessellator rejects is dropped rather than
            // aborting the load: one malformed shape in the source must not
            // cost the player the entire map.
            log::warn!("skipping polygon that failed tessellation: {error}");
            return;
        }
    };

    let base = geometry.vertices.len() as u32;
    geometry.vertices.extend(
        polygon
            .exterior
            .iter()
            .chain(polygon.holes.iter().flatten())
            .map(|&position| MapVertex {
                position,
                feature: feature_index,
            }),
    );
    geometry
        .indices
        .extend(triangles.into_iter().map(|index| base + index as u32));
}

/// Emits the closed loop of segments around a ring.
fn ring_segments(ring: &[[f32; 2]]) -> impl Iterator<Item = BorderSegment> + '_ {
    (0..ring.len()).map(move |i| BorderSegment {
        start: ring[i],
        end: ring[(i + 1) % ring.len()],
    })
}

/// Twice the signed area of a ring (the shoelace sum), positive when the ring
/// winds counter-clockwise.
fn signed_area(ring: &[[f32; 2]]) -> f64 {
    let mut sum = 0.0;
    for i in 0..ring.len() {
        let [x0, y0] = ring[i].map(f64::from);
        let [x1, y1] = ring[(i + 1) % ring.len()].map(f64::from);
        sum += x0 * y1 - x1 * y0;
    }
    sum / 2.0
}

/// Area-weighted centroid of a ring.
///
/// Falls back to the average of the points when the ring has negligible area,
/// where the centroid formula divides by ~zero and would produce nonsense.
fn centroid(ring: &[[f32; 2]]) -> [f32; 2] {
    let area = signed_area(ring);
    if area.abs() < 1e-12 {
        let count = ring.len().max(1) as f64;
        let (sx, sy) = ring.iter().fold((0.0, 0.0), |(sx, sy), &[x, y]| {
            (sx + f64::from(x), sy + f64::from(y))
        });
        return [(sx / count) as f32, (sy / count) as f32];
    }

    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    for i in 0..ring.len() {
        let [x0, y0] = ring[i].map(f64::from);
        let [x1, y1] = ring[(i + 1) % ring.len()].map(f64::from);
        let cross = x0 * y1 - x1 * y0;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    let scale = 1.0 / (6.0 * area);
    [(cx * scale) as f32, (cy * scale) as f32]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::Equirectangular;

    fn square(size: f64, offset: f64) -> Polygon {
        Polygon {
            exterior: vec![
                [offset, offset],
                [offset + size, offset],
                [offset + size, offset + size],
                [offset, offset + size],
                // GeoJSON repeats the first point to close the ring.
                [offset, offset],
            ],
            holes: Vec::new(),
        }
    }

    fn feature(name: &str, polygons: Vec<Polygon>) -> Feature {
        Feature {
            attributes: FeatureAttributes {
                name: name.to_owned(),
                ..Default::default()
            },
            polygons,
            polylines: Vec::new(),
        }
    }

    #[test]
    fn a_square_becomes_two_triangles() {
        let geometry = build(
            &[feature("Square", vec![square(10.0, 0.0)])],
            &Equirectangular,
        );
        // The closing duplicate must be gone, leaving four corners.
        assert_eq!(geometry.vertices.len(), 4);
        assert_eq!(geometry.triangle_count(), 2);
        assert_eq!(geometry.features.len(), 1);
        assert_eq!(geometry.features[0].triangle_count(), 2);
    }

    #[test]
    fn every_index_addresses_a_real_vertex() {
        // An off-by-one in the per-polygon index base would read past the
        // vertex buffer on the GPU, which is far harder to diagnose there.
        let geometry = build(
            &[
                feature("A", vec![square(10.0, 0.0), square(5.0, 40.0)]),
                feature("B", vec![square(8.0, -30.0)]),
            ],
            &Equirectangular,
        );
        let vertex_count = geometry.vertices.len() as u32;
        assert!(geometry.indices.iter().all(|&i| i < vertex_count));
        assert_eq!(geometry.indices.len() % 3, 0);
    }

    #[test]
    fn each_vertex_carries_its_own_feature_index() {
        let geometry = build(
            &[
                feature("First", vec![square(10.0, 0.0)]),
                feature("Second", vec![square(10.0, 50.0)]),
            ],
            &Equirectangular,
        );
        // Every index in a feature's range must reach a vertex tagged with that
        // feature, or per-country recolouring would bleed across borders.
        for (index, map_feature) in geometry.features.iter().enumerate() {
            for i in map_feature.index_range.clone() {
                let vertex = geometry.vertices[geometry.indices[i as usize] as usize];
                assert_eq!(vertex.feature, index as u32);
            }
        }
    }

    #[test]
    fn feature_index_ranges_tile_the_index_buffer_without_gaps() {
        let geometry = build(
            &[
                feature("A", vec![square(10.0, 0.0)]),
                feature("B", vec![square(10.0, 50.0)]),
                feature("C", vec![square(10.0, -50.0)]),
            ],
            &Equirectangular,
        );
        let mut cursor = 0;
        for map_feature in &geometry.features {
            assert_eq!(map_feature.index_range.start, cursor);
            cursor = map_feature.index_range.end;
        }
        assert_eq!(cursor as usize, geometry.indices.len());
    }

    #[test]
    fn holes_are_cut_out_of_the_fill() {
        let solid = build(
            &[feature("Solid", vec![square(10.0, 0.0)])],
            &Equirectangular,
        );
        let mut with_hole = square(10.0, 0.0);
        with_hole.holes.push(vec![
            [3.0, 3.0],
            [7.0, 3.0],
            [7.0, 7.0],
            [3.0, 7.0],
            [3.0, 3.0],
        ]);
        let holed = build(&[feature("Holed", vec![with_hole])], &Equirectangular);

        // A hole adds vertices and triangles rather than being ignored.
        assert!(holed.vertices.len() > solid.vertices.len());
        assert!(holed.triangle_count() > solid.triangle_count());
    }

    #[test]
    fn borders_close_each_ring() {
        let geometry = build(
            &[feature("Square", vec![square(10.0, 0.0)])],
            &Equirectangular,
        );
        assert_eq!(geometry.borders.len(), 4, "four corners, four segments");
        // Following the segments must return to the start.
        let mut point = geometry.borders[0].start;
        for segment in &geometry.borders {
            assert_eq!(segment.start, point);
            point = segment.end;
        }
        assert_eq!(point, geometry.borders[0].start);
    }

    #[test]
    fn label_anchor_sits_on_the_largest_polygon() {
        // A big mainland at the origin plus a tiny distant island: the label
        // must land on the mainland, not midway between them.
        let geometry = build(
            &[feature(
                "Mainland",
                vec![square(20.0, 0.0), square(1.0, 100.0)],
            )],
            &Equirectangular,
        );
        let [x, y] = geometry.features[0].label_anchor;
        assert!((x - 10.0).abs() < 0.5, "anchor x {x} not on the mainland");
        assert!((y - 10.0).abs() < 0.5, "anchor y {y} not on the mainland");
    }

    #[test]
    fn centroid_of_a_square_is_its_middle() {
        let ring = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let [x, y] = centroid(&ring);
        assert!(
            (x - 5.0).abs() < 1e-4 && (y - 5.0).abs() < 1e-4,
            "got {x},{y}"
        );
    }

    #[test]
    fn centroid_of_a_degenerate_ring_is_finite() {
        // Collinear points have zero area; the formula divides by it.
        let [x, y] = centroid(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]);
        assert!(x.is_finite() && y.is_finite(), "got {x},{y}");
    }

    #[test]
    fn features_with_no_usable_geometry_are_dropped() {
        let sliver = Polygon {
            exterior: vec![[0.0, 0.0], [1.0, 1.0]],
            holes: Vec::new(),
        };
        let geometry = build(
            &[
                feature("Sliver", vec![sliver]),
                feature("Real", vec![square(10.0, 0.0)]),
            ],
            &Equirectangular,
        );
        assert_eq!(geometry.features.len(), 1);
        assert_eq!(geometry.features[0].attributes.name, "Real");
    }

    #[test]
    fn bounds_cover_the_whole_world_geometry() {
        let geometry = build(
            &[
                feature("West", vec![square(10.0, -50.0)]),
                feature("East", vec![square(10.0, 60.0)]),
            ],
            &Equirectangular,
        );
        assert_eq!(geometry.bounds.min, [-50.0, -50.0]);
        assert_eq!(geometry.bounds.max, [70.0, 70.0]);
    }

    #[test]
    fn empty_input_produces_empty_geometry_not_a_panic() {
        let geometry = build(&[], &Equirectangular);
        assert!(geometry.is_empty());
        assert!(geometry.bounds.is_empty());
    }
}
