//! Turning province outlines into GPU geometry for the map overlay.
//!
//! Provinces are drawn *over* the base map rather than replacing it, so this
//! produces a translucent fill per province plus the lines between them. The
//! fill is clipped to land by the renderer's stencil mask, not here — trying to
//! clip polygons against the coastline on the CPU would be slow and would
//! throw away the crisp vector coastline the base map already has.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use moc_geo::Bounds;

use crate::hierarchy::ProvinceId;
use crate::trace::{ProvinceOutline, Ring, signed_area};

/// One vertex of the province fill.
///
/// The province index travels with the vertex so the shader can look its colour
/// up in a palette buffer — recolouring the whole map for a different map mode
/// is then one buffer write rather than a geometry rebuild.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct OverlayVertex {
    pub position: [f32; 2],
    pub province: u32,
}

/// One border segment, expanded into a screen-space quad by the vertex shader.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct OverlaySegment {
    pub start: [f32; 2],
    pub end: [f32; 2],
}

/// Everything the renderer needs to draw the province layer.
#[derive(Debug, Clone, Default)]
pub struct ProvinceOverlay {
    pub vertices: Vec<OverlayVertex>,
    pub indices: Vec<u32>,
    pub borders: Vec<OverlaySegment>,
    /// Each province's slice of `indices`, so one province can be addressed
    /// without a separate draw call per province.
    pub ranges: Vec<Range<u32>>,
    pub bounds: Bounds,
}

impl ProvinceOverlay {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// The index range covering a province's triangles.
    pub fn range_of(&self, province: ProvinceId) -> Option<Range<u32>> {
        self.ranges.get(province.index()).cloned()
    }
}

/// Builds the overlay from traced province outlines.
pub fn build(outlines: &[ProvinceOutline]) -> ProvinceOverlay {
    let started = std::time::Instant::now();
    let estimated: usize = outlines.iter().map(ProvinceOutline::point_count).sum();

    let mut overlay = ProvinceOverlay {
        vertices: Vec::with_capacity(estimated),
        indices: Vec::with_capacity(estimated * 3),
        // Borders come from the province rings, so a border shared by two
        // provinces is emitted twice. Both copies are the identical line — the
        // arcs guarantee that — so they draw exactly on top of each other, and
        // an opaque border colour makes the duplication invisible. Deduplicating
        // would cost a hash of every segment to save one overdraw of a one-pixel
        // line.
        borders: Vec::with_capacity(estimated),
        ranges: Vec::with_capacity(outlines.len()),
        bounds: Bounds::EMPTY,
    };

    for outline in outlines {
        let start = overlay.indices.len() as u32;
        if !outline.is_empty() {
            append_province(&mut overlay, outline);
            overlay.bounds.union(outline.bounds);
        }
        overlay.ranges.push(start..overlay.indices.len() as u32);
    }

    log::info!(
        "built the province overlay: {} vertices, {} triangles, {} border segments in {:.0} ms",
        overlay.vertices.len(),
        overlay.triangle_count(),
        overlay.borders.len(),
        started.elapsed().as_secs_f64() * 1000.0,
    );
    overlay
}

/// Triangulates one province and appends it to the shared buffers.
fn append_province(overlay: &mut ProvinceOverlay, outline: &ProvinceOutline) {
    let province = outline.province.0;

    for ring in &outline.rings {
        overlay.borders.extend(ring_segments(ring));
    }

    // Rings arrive already oriented: solid areas counter-clockwise, holes
    // clockwise. Each solid ring is triangulated together with the holes that
    // fall inside it, so a province made of several islands, each possibly
    // holed, comes out right.
    let shells: Vec<usize> = (0..outline.rings.len())
        .filter(|&index| signed_area(&outline.rings[index]) > 0.0)
        .collect();
    let holes: Vec<usize> = (0..outline.rings.len())
        .filter(|&index| signed_area(&outline.rings[index]) <= 0.0)
        .collect();

    for &shell in &shells {
        let owned: Vec<usize> = holes
            .iter()
            .copied()
            .filter(|&hole| {
                // A hole belongs to the smallest shell containing it; with one
                // shell that is trivially this one.
                shells.len() == 1
                    || ring_contains(&outline.rings[shell], first_point(&outline.rings[hole]))
            })
            .collect();
        triangulate(
            overlay,
            &outline.rings[shell],
            &owned,
            &outline.rings,
            province,
        );
    }

    // A province whose rings are all holes cannot happen for well-formed
    // geometry, but a degenerate one-pixel province can trace to a single
    // clockwise ring. Draw it rather than dropping it.
    if shells.is_empty() {
        for &hole in &holes {
            triangulate(overlay, &outline.rings[hole], &[], &outline.rings, province);
        }
    }
}

fn first_point(ring: &Ring) -> [f32; 2] {
    ring.first().copied().unwrap_or([0.0, 0.0])
}

/// Ear-clips a shell with its holes into the shared buffers.
fn triangulate(
    overlay: &mut ProvinceOverlay,
    shell: &Ring,
    holes: &[usize],
    rings: &[Ring],
    province: u32,
) {
    if shell.len() < 3 {
        return;
    }

    let mut flat: Vec<f64> = Vec::with_capacity((shell.len() + holes.len() * 8) * 2);
    for point in shell {
        flat.push(f64::from(point[0]));
        flat.push(f64::from(point[1]));
    }
    let mut hole_starts = Vec::with_capacity(holes.len());
    for &hole in holes {
        if rings[hole].len() < 3 {
            continue;
        }
        hole_starts.push(flat.len() / 2);
        for point in &rings[hole] {
            flat.push(f64::from(point[0]));
            flat.push(f64::from(point[1]));
        }
    }

    let triangles = match earcutr::earcut(&flat, &hole_starts, 2) {
        Ok(triangles) => triangles,
        Err(error) => {
            // One malformed province must not cost the whole overlay.
            log::debug!("skipping a province ring that failed tessellation: {error}");
            return;
        }
    };

    let base = overlay.vertices.len() as u32;
    overlay
        .vertices
        .extend(flat.chunks_exact(2).map(|point| OverlayVertex {
            position: [point[0] as f32, point[1] as f32],
            province,
        }));
    overlay
        .indices
        .extend(triangles.into_iter().map(|index| base + index as u32));
}

fn ring_segments(ring: &Ring) -> impl Iterator<Item = OverlaySegment> + '_ {
    (0..ring.len()).map(move |index| OverlaySegment {
        start: ring[index],
        end: ring[(index + 1) % ring.len()],
    })
}

/// Ray-casting containment test, used to match holes to the shell they cut.
fn ring_contains(ring: &Ring, point: [f32; 2]) -> bool {
    let mut inside = false;
    let mut previous = ring.len() - 1;
    for current in 0..ring.len() {
        let (a, b) = (ring[current], ring[previous]);
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let t = (point[1] - a[1]) / (b[1] - a[1]);
            if point[0] < a[0] + t * (b[0] - a[0]) {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(province: u32, rings: Vec<Ring>) -> ProvinceOutline {
        let mut bounds = Bounds::EMPTY;
        for ring in &rings {
            for point in ring {
                bounds.expand(*point);
            }
        }
        ProvinceOutline {
            province: ProvinceId(province),
            rings,
            bounds,
        }
    }

    /// A counter-clockwise square, which is how a solid ring is wound.
    fn square(x: f32, y: f32, size: f32) -> Ring {
        vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]]
    }

    /// The same square wound clockwise, which is how a hole is wound.
    fn hole(x: f32, y: f32, size: f32) -> Ring {
        let mut ring = square(x, y, size);
        ring.reverse();
        ring
    }

    #[test]
    fn a_square_province_becomes_two_triangles() {
        let overlay = build(&[outline(0, vec![square(0.0, 0.0, 10.0)])]);
        assert_eq!(overlay.vertices.len(), 4);
        assert_eq!(overlay.triangle_count(), 2);
        assert_eq!(overlay.borders.len(), 4);
        assert_eq!(overlay.ranges[0], 0..6);
    }

    #[test]
    fn every_vertex_carries_its_own_province() {
        let overlay = build(&[
            outline(0, vec![square(0.0, 0.0, 10.0)]),
            outline(1, vec![square(20.0, 0.0, 10.0)]),
        ]);
        for (province, range) in overlay.ranges.iter().enumerate() {
            for index in range.clone() {
                let vertex = overlay.vertices[overlay.indices[index as usize] as usize];
                assert_eq!(vertex.province, province as u32);
            }
        }
    }

    #[test]
    fn index_ranges_tile_the_buffer_without_gaps() {
        let overlay = build(&[
            outline(0, vec![square(0.0, 0.0, 10.0)]),
            outline(1, vec![square(20.0, 0.0, 10.0)]),
            outline(2, vec![square(40.0, 0.0, 10.0)]),
        ]);
        let mut cursor = 0;
        for range in &overlay.ranges {
            assert_eq!(range.start, cursor);
            cursor = range.end;
        }
        assert_eq!(cursor as usize, overlay.indices.len());
    }

    #[test]
    fn a_hole_is_cut_out_of_its_shell() {
        let solid = build(&[outline(0, vec![square(0.0, 0.0, 10.0)])]);
        let holed = build(&[outline(
            0,
            vec![square(0.0, 0.0, 10.0), hole(3.0, 3.0, 4.0)],
        )]);
        assert!(holed.triangle_count() > solid.triangle_count());
        assert!(holed.vertices.len() > solid.vertices.len());
    }

    #[test]
    fn an_empty_province_still_gets_an_empty_range() {
        // Ranges are indexed by province id, so a province that traced to
        // nothing must still occupy its slot or every later province shifts.
        let overlay = build(&[
            outline(0, vec![square(0.0, 0.0, 10.0)]),
            outline(1, Vec::new()),
            outline(2, vec![square(20.0, 0.0, 10.0)]),
        ]);
        assert_eq!(overlay.ranges.len(), 3);
        assert!(overlay.ranges[1].is_empty());
        assert_eq!(overlay.range_of(ProvinceId(2)).unwrap().len(), 6);
    }

    #[test]
    fn islands_of_one_province_are_all_triangulated() {
        let overlay = build(&[outline(
            0,
            vec![square(0.0, 0.0, 10.0), square(30.0, 0.0, 10.0)],
        )]);
        assert_eq!(overlay.triangle_count(), 4, "both islands should be filled");
    }

    #[test]
    fn every_index_addresses_a_real_vertex() {
        let overlay = build(&[
            outline(0, vec![square(0.0, 0.0, 10.0), hole(3.0, 3.0, 4.0)]),
            outline(1, vec![square(30.0, 0.0, 10.0)]),
        ]);
        let count = overlay.vertices.len() as u32;
        assert!(overlay.indices.iter().all(|&index| index < count));
        assert_eq!(overlay.indices.len() % 3, 0);
    }

    #[test]
    fn bounds_cover_every_province() {
        let overlay = build(&[
            outline(0, vec![square(-10.0, -5.0, 10.0)]),
            outline(1, vec![square(20.0, 0.0, 10.0)]),
        ]);
        assert_eq!(overlay.bounds.min, [-10.0, -5.0]);
        assert_eq!(overlay.bounds.max, [30.0, 10.0]);
    }

    #[test]
    fn the_vertex_layout_matches_what_the_shader_expects() {
        assert_eq!(std::mem::size_of::<OverlayVertex>(), 12);
        assert_eq!(std::mem::size_of::<OverlaySegment>(), 16);
    }
}
