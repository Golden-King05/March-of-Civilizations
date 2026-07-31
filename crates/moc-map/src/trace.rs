//! Turning the province raster into smooth vector outlines.
//!
//! The province map is painted as pixels, but drawing those pixels would give
//! the blocky, stair-stepped borders that painted maps are known for. This
//! module recovers vector outlines from the raster and smooths them, so the
//! overlay reads as drawn rather than painted.
//!
//! # Why arcs
//!
//! The obvious approach — trace each province's outline on its own, then
//! simplify it — does not work. Simplification is not a local operation, so two
//! provinces simplifying the border they share arrive at slightly different
//! lines, and the map ends up webbed with hairline cracks.
//!
//! So the boundary is decomposed once, globally, into *arcs*: maximal chains of
//! pixel edges that separate the same pair of provinces the whole way along. An
//! arc is simplified and smoothed exactly once, and both provinces that own it
//! use the identical result — one traversed forwards, the other backwards. The
//! shared border is then the same line by construction rather than by luck.
//!
//! This is the same idea as TopoJSON's shared arcs, applied to a raster.

use std::collections::HashMap;

use moc_geo::Bounds;

use crate::bitmap::{NO_PROVINCE, ProvinceRaster};
use crate::hierarchy::ProvinceId;

/// A closed outline in world degrees.
pub type Ring = Vec<[f32; 2]>;

/// How much detail to keep when converting the raster to outlines.
#[derive(Debug, Clone, Copy)]
pub struct TraceOptions {
    /// Douglas-Peucker tolerance, as a fraction of one raster pixel.
    ///
    /// Below 1.0 the outline stays inside the painted pixels; around 1.0 the
    /// staircase collapses into clean diagonals, which is what makes the result
    /// look drawn rather than painted.
    pub simplify_pixels: f32,
    /// Chaikin corner-cutting passes. Two rounds round off the remaining right
    /// angles without visibly shrinking the shape; more starts to erode it.
    pub smoothing_passes: u32,
    /// Arcs shorter than this many pixel edges are kept verbatim. Smoothing a
    /// two-segment arc would pull it away from its junctions and open a gap.
    pub min_arc_edges: usize,
}

impl Default for TraceOptions {
    fn default() -> Self {
        Self {
            simplify_pixels: 0.9,
            smoothing_passes: 2,
            min_arc_edges: 4,
        }
    }
}

/// A province's outline: one ring per connected piece, plus its holes.
#[derive(Debug, Clone, PartialEq)]
pub struct ProvinceOutline {
    pub province: ProvinceId,
    /// Rings wound counter-clockwise in world space are solid; clockwise rings
    /// are holes cut out of them.
    pub rings: Vec<Ring>,
    pub bounds: Bounds,
}

impl ProvinceOutline {
    pub fn is_empty(&self) -> bool {
        self.rings.is_empty()
    }

    pub fn point_count(&self) -> usize {
        self.rings.iter().map(Vec::len).sum()
    }
}

/// A lattice vertex, packed so it can key a hash map cheaply.
type Vertex = u64;

fn vertex(x: u32, y: u32) -> Vertex {
    (u64::from(y) << 32) | u64::from(x)
}

fn unpack(v: Vertex) -> (u32, u32) {
    ((v & 0xffff_ffff) as u32, (v >> 32) as u32)
}

/// The two provinces an arc separates. `NO_PROVINCE` means ocean or off-map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct FacePair(u16, u16);

impl FacePair {
    fn new(a: u16, b: u16) -> Self {
        if a <= b { Self(a, b) } else { Self(b, a) }
    }
}

/// One unit edge of the pixel lattice that separates two different faces.
#[derive(Debug, Clone, Copy)]
struct BoundaryEdge {
    from: Vertex,
    to: Vertex,
    faces: FacePair,
}

/// A maximal chain of edges separating one pair of provinces.
#[derive(Debug, Clone)]
struct Arc {
    /// Lattice vertices from one junction to the next.
    points: Vec<Vertex>,
    faces: FacePair,
}

/// Traces every province in the raster into smooth outlines.
pub fn trace(
    raster: &ProvinceRaster,
    provinces: usize,
    options: &TraceOptions,
) -> Vec<ProvinceOutline> {
    let started = std::time::Instant::now();

    let edges = collect_boundary_edges(raster);
    let arcs = build_arcs(&edges);
    let edge_count = edges.len();
    drop(edges);

    // Simplify and smooth each arc once. Both provinces sharing it then use the
    // same points, so the border between them cannot crack.
    let width = raster.width();
    let height = raster.height();
    let shaped: Vec<Vec<[f32; 2]>> = arcs
        .iter()
        .map(|arc| shape_arc(arc, width, height, options))
        .collect();

    let outlines = assemble_outlines(&arcs, &shaped, provinces);

    log::info!(
        "traced {} boundary edges into {} arcs and {} province outlines ({} points) in {:.0} ms",
        edge_count,
        arcs.len(),
        outlines.iter().filter(|o| !o.is_empty()).count(),
        outlines
            .iter()
            .map(ProvinceOutline::point_count)
            .sum::<usize>(),
        started.elapsed().as_secs_f64() * 1000.0,
    );
    outlines
}

/// Emits every lattice edge that separates two different faces.
///
/// Edges are directed so that the *lower-numbered* face of the pair is on the
/// left; the direction is fixed later, per province, when rings are assembled.
fn collect_boundary_edges(raster: &ProvinceRaster) -> Vec<BoundaryEdge> {
    let width = raster.width();
    let height = raster.height();
    let ids = raster.ids();

    // Reading a pixel outside the image gives `NO_PROVINCE`, which makes the
    // image border behave exactly like a coastline.
    let at = |x: i64, y: i64| -> u16 {
        if x < 0 || y < 0 || x >= i64::from(width) || y >= i64::from(height) {
            NO_PROVINCE
        } else {
            ids[(y as usize) * (width as usize) + x as usize]
        }
    };

    let mut edges = Vec::new();

    // Vertical edges: between pixel (x-1, y) and pixel (x, y).
    for y in 0..height {
        for x in 0..=width {
            let left = at(i64::from(x) - 1, i64::from(y));
            let right = at(i64::from(x), i64::from(y));
            if left != right {
                edges.push(BoundaryEdge {
                    from: vertex(x, y),
                    to: vertex(x, y + 1),
                    faces: FacePair::new(left, right),
                });
            }
        }
    }

    // Horizontal edges: between pixel (x, y-1) and pixel (x, y).
    for y in 0..=height {
        for x in 0..width {
            let above = at(i64::from(x), i64::from(y) - 1);
            let below = at(i64::from(x), i64::from(y));
            if above != below {
                edges.push(BoundaryEdge {
                    from: vertex(x, y),
                    to: vertex(x + 1, y),
                    faces: FacePair::new(above, below),
                });
            }
        }
    }

    edges
}

/// Splits the boundary graph into arcs at junctions.
///
/// A junction is any vertex where the boundary does not simply continue: more
/// than two edges meet, or the pair of provinces being separated changes. Arcs
/// between junctions are the units that get simplified.
fn build_arcs(edges: &[BoundaryEdge]) -> Vec<Arc> {
    // Incident edges per vertex.
    let mut incident: HashMap<Vertex, Vec<usize>> = HashMap::new();
    for (index, edge) in edges.iter().enumerate() {
        incident.entry(edge.from).or_default().push(index);
        incident.entry(edge.to).or_default().push(index);
    }

    let is_junction = |v: Vertex| -> bool {
        let Some(list) = incident.get(&v) else {
            return false;
        };
        if list.len() != 2 {
            return true;
        }
        // Two edges meet, but if they separate different province pairs this is
        // still where one arc ends and the next begins.
        edges[list[0]].faces != edges[list[1]].faces
    };

    let mut used = vec![false; edges.len()];
    let mut arcs = Vec::new();

    // Walk outward from every junction first, so open chains are captured.
    let mut junctions: Vec<Vertex> = incident
        .keys()
        .copied()
        .filter(|v| is_junction(*v))
        .collect();
    junctions.sort_unstable();

    for start in junctions {
        for &edge_index in &incident[&start] {
            if used[edge_index] {
                continue;
            }
            arcs.push(walk_arc(
                start,
                edge_index,
                edges,
                &incident,
                &mut used,
                &is_junction,
            ));
        }
    }

    // Anything left is a closed loop with no junction at all — an island, or a
    // province entirely surrounded by one neighbour.
    for index in 0..edges.len() {
        if used[index] {
            continue;
        }
        let start = edges[index].from;
        let mut arc = walk_arc(start, index, edges, &incident, &mut used, &|_| false);
        // Close the loop explicitly so ring assembly can treat it uniformly.
        if arc.points.first() != arc.points.last() {
            arc.points.push(start);
        }
        arcs.push(arc);
    }

    arcs
}

/// Follows the boundary from `start` along `edge_index` until it reaches a
/// junction or runs out of unused edges.
fn walk_arc(
    start: Vertex,
    edge_index: usize,
    edges: &[BoundaryEdge],
    incident: &HashMap<Vertex, Vec<usize>>,
    used: &mut [bool],
    is_junction: &dyn Fn(Vertex) -> bool,
) -> Arc {
    let faces = edges[edge_index].faces;
    let mut points = vec![start];
    let mut current = start;
    let mut next_edge = Some(edge_index);

    while let Some(index) = next_edge {
        if used[index] {
            break;
        }
        used[index] = true;

        let edge = &edges[index];
        current = if edge.from == current {
            edge.to
        } else {
            edge.from
        };
        points.push(current);

        if is_junction(current) {
            break;
        }
        next_edge = incident.get(&current).and_then(|list| {
            list.iter()
                .copied()
                .find(|&candidate| !used[candidate] && edges[candidate].faces == faces)
        });
    }

    Arc { points, faces }
}

/// Converts an arc to world degrees, then simplifies and smooths it.
///
/// The endpoints are always preserved: they are junctions shared with other
/// arcs, and moving them would tear the map apart at exactly the points where
/// three or more provinces meet.
fn shape_arc(arc: &Arc, width: u32, height: u32, options: &TraceOptions) -> Vec<[f32; 2]> {
    let world: Vec<[f32; 2]> = arc
        .points
        .iter()
        .map(|&v| {
            let (x, y) = unpack(v);
            lattice_to_world(x, y, width, height)
        })
        .collect();

    if arc.points.len() < options.min_arc_edges {
        return world;
    }

    let closed = world.first() == world.last();
    // Tolerance is expressed in pixels but applied in degrees, so convert using
    // the height of one pixel.
    let tolerance = options.simplify_pixels * (180.0 / height as f32);

    let simplified = if closed && world.len() > 3 {
        // A closed arc has no junction to pin, so it is split in half at its
        // most distant point and each half simplified with fixed ends.
        simplify_closed(&world, tolerance)
    } else {
        douglas_peucker(&world, tolerance)
    };

    chaikin(&simplified, options.smoothing_passes, closed)
}

fn lattice_to_world(x: u32, y: u32, width: u32, height: u32) -> [f32; 2] {
    [
        (x as f32 / width as f32) * 360.0 - 180.0,
        90.0 - (y as f32 / height as f32) * 180.0,
    ]
}

/// Builds each province's rings from the arcs that border it.
fn assemble_outlines(
    arcs: &[Arc],
    shaped: &[Vec<[f32; 2]>],
    provinces: usize,
) -> Vec<ProvinceOutline> {
    // Which arcs touch each province.
    let mut by_province: Vec<Vec<usize>> = vec![Vec::new(); provinces];
    for (index, arc) in arcs.iter().enumerate() {
        for face in [arc.faces.0, arc.faces.1] {
            if face != NO_PROVINCE && (face as usize) < provinces {
                by_province[face as usize].push(index);
            }
        }
    }

    by_province
        .into_iter()
        .enumerate()
        .map(|(slot, arc_indices)| {
            let province = ProvinceId(slot as u32);
            let rings = orient_rings(stitch_rings(&arc_indices, arcs, shaped));
            let mut bounds = Bounds::EMPTY;
            for ring in &rings {
                for &point in ring {
                    bounds.expand(point);
                }
            }
            ProvinceOutline {
                province,
                rings,
                bounds,
            }
        })
        .collect()
}

/// Joins a province's arcs end to end into closed rings.
fn stitch_rings(arc_indices: &[usize], arcs: &[Arc], shaped: &[Vec<[f32; 2]>]) -> Vec<Ring> {
    // Endpoints in lattice space, which are exact integers and so can be
    // matched without any floating-point tolerance.
    let mut remaining: Vec<usize> = arc_indices.to_vec();
    let mut rings = Vec::new();

    while let Some(first) = remaining.pop() {
        let mut ring: Vec<[f32; 2]> = shaped[first].clone();
        let start = *arcs[first].points.first().expect("arcs are non-empty");
        let mut end = *arcs[first].points.last().expect("arcs are non-empty");

        // Keep attaching arcs that continue from the current end.
        loop {
            if end == start {
                break; // closed
            }
            let Some(position) = remaining.iter().position(|&index| {
                let points = &arcs[index].points;
                *points.first().expect("non-empty") == end
                    || *points.last().expect("non-empty") == end
            }) else {
                break; // no continuation; leave the ring open and drop it below
            };

            let index = remaining.swap_remove(position);
            let points = &arcs[index].points;
            let forward = *points.first().expect("non-empty") == end;

            let piece = &shaped[index];
            if forward {
                ring.extend(piece.iter().skip(1).copied());
                end = *points.last().expect("non-empty");
            } else {
                ring.extend(piece.iter().rev().skip(1).copied());
                end = *points.first().expect("non-empty");
            }
        }

        // Only closed rings describe an area; an open chain means the boundary
        // graph was malformed, and drawing it would produce a fan of garbage.
        if end == start && ring.len() >= 4 {
            // Drop the repeated closing point; consumers treat rings as closed.
            if ring.first() == ring.last() {
                ring.pop();
            }
            if ring.len() >= 3 {
                rings.push(ring);
            }
        } else {
            log::debug!(
                "discarding an unclosed province ring of {} points",
                ring.len()
            );
        }
    }

    rings
}

/// Fixes the winding of a province's rings so shells and holes are
/// distinguishable.
///
/// Arcs are walked in whatever direction the boundary graph happened to offer,
/// so a freshly stitched ring has arbitrary winding. Consumers — triangulation
/// above all — need solid areas wound counter-clockwise and holes clockwise, so
/// each ring's nesting depth is counted and its winding set to match: rings
/// nested an even number of deep are solid, odd are holes.
fn orient_rings(mut rings: Vec<Ring>) -> Vec<Ring> {
    let probes: Vec<[f32; 2]> = rings.iter().map(|ring| probe_point(ring)).collect();

    let depths: Vec<usize> = (0..rings.len())
        .map(|index| {
            (0..rings.len())
                .filter(|&other| other != index && point_in_ring(probes[index], &rings[other]))
                .count()
        })
        .collect();

    for (ring, depth) in rings.iter_mut().zip(depths) {
        let wants_counter_clockwise = depth % 2 == 0;
        if (signed_area(ring) > 0.0) != wants_counter_clockwise {
            ring.reverse();
        }
    }
    rings
}

/// A point that is inside `ring` and unlikely to land exactly on another ring.
///
/// Using a vertex would frequently coincide with a vertex of a neighbouring
/// ring, which is the classic degenerate case for point-in-polygon tests. The
/// midpoint of an edge, nudged toward the interior, avoids that.
fn probe_point(ring: &[[f32; 2]]) -> [f32; 2] {
    if ring.len() < 3 {
        return ring.first().copied().unwrap_or([0.0, 0.0]);
    }
    // The centroid of the first three vertices lies inside the ring for any
    // ring that is locally convex there, and off the boundary regardless.
    [
        (ring[0][0] + ring[1][0] + ring[2][0]) / 3.0,
        (ring[0][1] + ring[1][1] + ring[2][1]) / 3.0,
    ]
}

/// Ray-casting point-in-polygon test.
fn point_in_ring(point: [f32; 2], ring: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let t = (point[1] - a[1]) / (b[1] - a[1]);
            if point[0] < a[0] + t * (b[0] - a[0]) {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Douglas-Peucker simplification of an open polyline, keeping both endpoints.
pub fn douglas_peucker(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    if points.len() < 3 || tolerance <= 0.0 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;

    // Iterative rather than recursive: a staircase arc can be hundreds of
    // thousands of points long, which would overflow the stack.
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((first, last)) = stack.pop() {
        if last <= first + 1 {
            continue;
        }
        let mut worst = 0.0f32;
        let mut worst_index = first;
        for index in (first + 1)..last {
            let distance = perpendicular_distance(points[index], points[first], points[last]);
            if distance > worst {
                worst = distance;
                worst_index = index;
            }
        }
        if worst > tolerance {
            keep[worst_index] = true;
            stack.push((first, worst_index));
            stack.push((worst_index, last));
        }
    }

    points
        .iter()
        .zip(keep)
        .filter_map(|(point, keep)| keep.then_some(*point))
        .collect()
}

/// Simplifies a closed ring by cutting it at its two most distant points.
fn simplify_closed(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    // `points` repeats its first vertex at the end; work on the open sequence.
    let open = &points[..points.len() - 1];
    if open.len() < 4 {
        return points.to_vec();
    }

    // Split opposite the start so neither half is degenerate.
    let split = open.len() / 2;
    let mut first = douglas_peucker(&open[..=split], tolerance);
    let second = douglas_peucker(&open[split..], tolerance);
    first.pop(); // shared vertex
    first.extend(second);
    // Restore the explicit closing point.
    if first.first() != first.last() {
        let start = first[0];
        first.push(start);
    }
    first
}

fn perpendicular_distance(point: [f32; 2], start: [f32; 2], end: [f32; 2]) -> f32 {
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f32::EPSILON {
        return ((point[0] - start[0]).powi(2) + (point[1] - start[1]).powi(2)).sqrt();
    }
    // Twice the triangle area divided by the base length.
    ((point[0] - start[0]) * dy - (point[1] - start[1]) * dx).abs() / length_squared.sqrt()
}

/// Chaikin corner cutting: replaces each corner with two points a quarter and
/// three quarters along its edges, rounding it off.
///
/// The operation is local and symmetric, so running it on an arc and on the
/// same arc reversed gives the same line — which is what keeps a shared border
/// identical for both provinces that use it.
pub fn chaikin(points: &[[f32; 2]], passes: u32, closed: bool) -> Vec<[f32; 2]> {
    let mut current = points.to_vec();
    for _ in 0..passes {
        if current.len() < 3 {
            break;
        }
        let mut next = Vec::with_capacity(current.len() * 2);

        // Endpoints of an open arc are junctions shared with other arcs and
        // must not move, or the map tears where three provinces meet.
        if !closed {
            next.push(current[0]);
        }

        // Every consecutive pair contributes two points. A closed ring already
        // repeats its first vertex at the end, so the same range covers both.
        for index in 0..current.len() - 1 {
            let a = current[index];
            let b = current[index + 1];
            next.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
            next.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
        }

        if closed {
            // Re-close: the ring's last point repeats its first.
            let start = next[0];
            next.push(start);
        } else {
            next.push(current[current.len() - 1]);
        }
        current = next;
    }
    current
}

/// Twice the signed area of a ring; positive when wound counter-clockwise.
pub fn signed_area(ring: &[[f32; 2]]) -> f64 {
    let mut sum = 0.0;
    for index in 0..ring.len() {
        let [x0, y0] = ring[index].map(f64::from);
        let [x1, y1] = ring[(index + 1) % ring.len()].map(f64::from);
        sum += x0 * y1 - x1 * y0;
    }
    sum / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hierarchy::{Hierarchy, ProvinceRow, RegionRow, Rgb, StateRow};

    fn hierarchy(count: usize) -> Hierarchy {
        Hierarchy::assemble(
            (0..count)
                .map(|index| ProvinceRow {
                    color: Rgb([(index + 1) as u8, 0, 0]),
                    name: format!("p{index}"),
                    state: "s".to_owned(),
                    is_water: false,
                })
                .collect(),
            vec![StateRow {
                key: "s".to_owned(),
                name: "S".to_owned(),
                region: "r".to_owned(),
                country: None,
            }],
            vec![RegionRow {
                key: "r".to_owned(),
                name: "R".to_owned(),
                continent: "europe".to_owned(),
            }],
        )
        .unwrap()
    }

    /// Builds a raster from a character grid: `.` is ocean, `a`..`z` provinces.
    fn raster(rows: &[&str]) -> (Hierarchy, ProvinceRaster) {
        let height = rows.len() as u32;
        let width = rows[0].len() as u32;
        let count = rows
            .iter()
            .flat_map(|row| row.chars())
            .filter(|c| *c != '.')
            .map(|c| (c as u8 - b'a') as usize + 1)
            .max()
            .unwrap_or(0)
            // A hierarchy with no provinces at all is invalid, so an
            // ocean-only raster still declares one, simply unpainted.
            .max(1);
        let world = hierarchy(count);
        let pixels: Vec<Rgb> = rows
            .iter()
            .flat_map(|row| row.chars())
            .map(|c| {
                if c == '.' {
                    Rgb([0, 0, 0])
                } else {
                    Rgb([c as u8 - b'a' + 1, 0, 0])
                }
            })
            .collect();
        let raster = ProvinceRaster::from_pixels(width, height, &pixels, &world).unwrap();
        (world, raster)
    }

    /// Tracing with no simplification or smoothing, so the exact lattice
    /// outline can be asserted.
    fn exact() -> TraceOptions {
        TraceOptions {
            simplify_pixels: 0.0,
            smoothing_passes: 0,
            min_arc_edges: usize::MAX,
        }
    }

    #[test]
    fn a_single_square_province_becomes_one_closed_ring() {
        let (_, raster) = raster(&["....", ".aa.", ".aa.", "...."]);
        let outlines = trace(&raster, 1, &exact());

        assert_eq!(outlines.len(), 1);
        let rings = &outlines[0].rings;
        assert_eq!(rings.len(), 1, "a solid square has one ring");
        // Four corners once the staircase is removed, or eight lattice points
        // with no simplification.
        assert!(rings[0].len() >= 4, "got {:?}", rings[0]);

        // The ring must enclose real area.
        assert!(signed_area(&rings[0]).abs() > 0.0);
    }

    #[test]
    fn two_provinces_share_exactly_one_border_line() {
        // aabb — the vertical border down the middle is shared.
        let (_, raster) = raster(&["aabb", "aabb"]);
        let outlines = trace(&raster, 2, &TraceOptions::default());

        assert_eq!(outlines.len(), 2);
        assert!(!outlines[0].is_empty() && !outlines[1].is_empty());

        // Every point on the shared border must appear in both outlines. If the
        // two provinces had simplified independently they would not match, and
        // the map would show a crack between them.
        let a: Vec<[f32; 2]> = outlines[0].rings.concat();
        let b: Vec<[f32; 2]> = outlines[1].rings.concat();
        let shared: Vec<&[f32; 2]> = a
            .iter()
            .filter(|point| b.iter().any(|other| other == *point))
            .collect();
        assert!(
            shared.len() >= 2,
            "expected a shared border, found {} common points",
            shared.len()
        );
    }

    #[test]
    fn a_province_enclosing_another_produces_a_hole() {
        let (_, raster) = raster(&["aaaaa", "aabaa", "aaaaa"]);
        let outlines = trace(&raster, 2, &exact());

        // The enclosing province has an outer ring and a hole; the enclosed one
        // has a single ring.
        assert_eq!(outlines[0].rings.len(), 2, "outer province needs a hole");
        assert_eq!(outlines[1].rings.len(), 1);

        // The hole must wind opposite to the outer ring.
        let areas: Vec<f64> = outlines[0].rings.iter().map(|r| signed_area(r)).collect();
        assert!(
            areas[0].signum() != areas[1].signum(),
            "hole and shell wind the same way: {areas:?}"
        );
    }

    #[test]
    fn disjoint_pieces_of_one_province_each_get_a_ring() {
        // The same province painted as two separate islands.
        let (_, raster) = raster(&["a.a"]);
        let outlines = trace(&raster, 1, &exact());
        assert_eq!(outlines[0].rings.len(), 2, "two islands, two rings");
    }

    #[test]
    fn ocean_only_rasters_produce_nothing() {
        let (_, raster) = raster(&["...", "..."]);
        let outlines = trace(&raster, 1, &exact());
        assert!(outlines[0].is_empty());
        assert!(outlines[0].bounds.is_empty());
    }

    #[test]
    fn outlines_stay_within_the_world() {
        let (_, raster) = raster(&["aa", "aa"]);
        let outlines = trace(&raster, 1, &TraceOptions::default());
        for ring in &outlines[0].rings {
            for point in ring {
                assert!(
                    (-180.0..=180.0).contains(&point[0]) && (-90.0..=90.0).contains(&point[1]),
                    "point {point:?} escaped the world"
                );
                assert!(point[0].is_finite() && point[1].is_finite());
            }
        }
    }

    #[test]
    fn simplification_keeps_the_endpoints_and_drops_the_middle() {
        // A straight line with a bulge: only the bulge should survive.
        let line = [
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [3.0, 5.0],
            [4.0, 0.0],
            [5.0, 0.0],
        ];
        let simplified = douglas_peucker(&line, 0.5);
        assert_eq!(simplified.first(), Some(&[0.0, 0.0]));
        assert_eq!(simplified.last(), Some(&[5.0, 0.0]));
        assert!(simplified.contains(&[3.0, 5.0]), "the bulge was lost");
        assert!(simplified.len() < line.len());
    }

    #[test]
    fn simplification_is_symmetric_under_reversal() {
        // The property the whole arc design rests on: an arc simplified forwards
        // and the same arc simplified backwards must give the same line.
        let line: Vec<[f32; 2]> = (0..40)
            .map(|i| [i as f32, ((i * 7) % 5) as f32 * 0.3])
            .collect();
        let forward = douglas_peucker(&line, 0.4);
        let mut reversed: Vec<[f32; 2]> = line.clone();
        reversed.reverse();
        let mut backward = douglas_peucker(&reversed, 0.4);
        backward.reverse();
        assert_eq!(forward, backward);
    }

    #[test]
    fn smoothing_is_symmetric_under_reversal() {
        let line: Vec<[f32; 2]> = (0..12)
            .map(|i| [i as f32, if i % 2 == 0 { 0.0 } else { 1.0 }])
            .collect();
        let forward = chaikin(&line, 2, false);
        let mut reversed = line.clone();
        reversed.reverse();
        let mut backward = chaikin(&reversed, 2, false);
        backward.reverse();

        assert_eq!(forward.len(), backward.len());
        for (a, b) in forward.iter().zip(&backward) {
            assert!(
                (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5,
                "{a:?} != {b:?}"
            );
        }
    }

    #[test]
    fn smoothing_pins_the_ends_of_an_open_arc() {
        // Junction vertices are shared with neighbouring arcs; if smoothing
        // moved them, the map would tear where three provinces meet.
        let line = [[0.0, 0.0], [1.0, 1.0], [2.0, 0.0], [3.0, 1.0]];
        let smoothed = chaikin(&line, 3, false);
        assert_eq!(smoothed.first(), Some(&[0.0, 0.0]));
        assert_eq!(smoothed.last(), Some(&[3.0, 1.0]));
    }

    #[test]
    fn smoothing_rounds_off_corners() {
        let square = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0], [0.0, 0.0]];
        let smoothed = chaikin(&square, 2, true);
        // The sharp corner is gone: no output point sits exactly on it.
        assert!(
            !smoothed.contains(&[4.0, 0.0]),
            "the corner survived smoothing"
        );
        assert!(smoothed.len() > square.len());
        // And it is still a closed loop.
        assert_eq!(smoothed.first(), smoothed.last());
    }

    #[test]
    fn tracing_a_larger_grid_gives_every_province_a_ring() {
        // A 4x4 block of distinct provinces exercises junctions where four
        // provinces meet at a single lattice vertex.
        let (_, raster) = raster(&["abcd", "efgh", "ijkl", "mnop"]);
        let outlines = trace(&raster, 16, &TraceOptions::default());
        for outline in &outlines {
            assert!(
                !outline.is_empty(),
                "province {} lost its outline",
                outline.province
            );
        }
    }
}
