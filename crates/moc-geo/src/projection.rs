//! Map projections: WGS84 degrees in, world-space units out.
//!
//! Projection is an explicit, swappable step rather than something baked into
//! the loader. World units are degrees of longitude at the equator, so the
//! world spans x ∈ [-180, 180] with y up — a readable coordinate space where
//! camera positions can be reasoned about directly as map coordinates.

use crate::geometry::Bounds;

/// Maps geographic coordinates onto the flat world plane.
pub trait Projection: Send + Sync {
    /// Projects a longitude/latitude pair in degrees to world units.
    fn project(&self, lon_degrees: f64, lat_degrees: f64) -> [f32; 2];

    /// The full extent of the projected world, used to frame and clamp the
    /// camera.
    fn world_bounds(&self) -> Bounds;

    fn name(&self) -> &'static str;
}

/// Plate carrée: longitude and latitude used directly as x and y.
///
/// The default for the world map. It distorts area toward the poles but keeps
/// the arithmetic trivial, makes screen position a linear function of
/// coordinates, and is what a grand strategy world map is expected to look
/// like.
#[derive(Debug, Clone, Copy, Default)]
pub struct Equirectangular;

impl Projection for Equirectangular {
    fn project(&self, lon_degrees: f64, lat_degrees: f64) -> [f32; 2] {
        [lon_degrees as f32, lat_degrees as f32]
    }

    fn world_bounds(&self) -> Bounds {
        Bounds {
            min: [-180.0, -90.0],
            max: [180.0, 90.0],
        }
    }

    fn name(&self) -> &'static str {
        "Equirectangular"
    }
}

/// Latitude beyond which Web Mercator is clipped.
///
/// The projection sends the poles to infinity, so it is cut at the latitude
/// that makes the world exactly square — the same value every web map uses.
pub const MERCATOR_MAX_LATITUDE: f64 = 85.051_128_779_806_59;

/// Web Mercator: conformal, so shapes stay locally correct at the cost of
/// extreme area distortion near the poles.
///
/// Not the default, but kept implemented so the choice of projection stays a
/// one-line change rather than a refactor.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebMercator;

impl Projection for WebMercator {
    fn project(&self, lon_degrees: f64, lat_degrees: f64) -> [f32; 2] {
        // Clamping rather than discarding keeps polygons that run to the pole —
        // Antarctica, northern Greenland — closed instead of torn open.
        let lat = lat_degrees.clamp(-MERCATOR_MAX_LATITUDE, MERCATOR_MAX_LATITUDE);
        // The inverse Gudermannian, written as `asinh(tan φ)` rather than the
        // textbook `ln(tan(π/4 + φ/2))`. The two are mathematically equal, but
        // this form is built from odd functions, so it is exactly zero at the
        // equator and exactly antisymmetric across it — the other form leaves
        // rounding dust that shows up as an off-centre world.
        let y = lat.to_radians().tan().asinh().to_degrees();
        [lon_degrees as f32, y as f32]
    }

    fn world_bounds(&self) -> Bounds {
        Bounds {
            min: [-180.0, -180.0],
            max: [180.0, 180.0],
        }
    }

    fn name(&self) -> &'static str {
        "Web Mercator"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equirectangular_is_the_identity_on_degrees() {
        let projection = Equirectangular;
        assert_eq!(projection.project(0.0, 0.0), [0.0, 0.0]);
        assert_eq!(projection.project(-180.0, -90.0), [-180.0, -90.0]);
        assert_eq!(projection.project(180.0, 90.0), [180.0, 90.0]);
    }

    #[test]
    fn projected_points_stay_inside_the_declared_world_bounds() {
        // The camera clamps against `world_bounds`, so geometry escaping it
        // would be unreachable on screen.
        for projection in [
            &Equirectangular as &dyn Projection,
            &WebMercator as &dyn Projection,
        ] {
            let bounds = projection.world_bounds();
            for lon in [-180.0, -90.0, 0.0, 90.0, 180.0] {
                for lat in [-90.0, -85.0, 0.0, 45.0, 90.0] {
                    let [x, y] = projection.project(lon, lat);
                    assert!(
                        x >= bounds.min[0] && x <= bounds.max[0],
                        "{} sent lon {lon} to x {x}",
                        projection.name()
                    );
                    assert!(
                        y >= bounds.min[1] && y <= bounds.max[1],
                        "{} sent lat {lat} to y {y}",
                        projection.name()
                    );
                }
            }
        }
    }

    #[test]
    fn mercator_is_finite_at_the_poles() {
        // Unclamped, both of these would be infinite and would poison every
        // bounding box and vertex buffer they touched.
        let projection = WebMercator;
        for lat in [-90.0, 90.0, -1000.0, 1000.0] {
            let [x, y] = projection.project(10.0, lat);
            assert!(x.is_finite() && y.is_finite(), "lat {lat} produced {y}");
        }
    }

    #[test]
    fn mercator_preserves_the_equator_and_is_symmetric() {
        let projection = WebMercator;
        assert_eq!(projection.project(0.0, 0.0), [0.0, 0.0]);
        let north = projection.project(0.0, 45.0)[1];
        let south = projection.project(0.0, -45.0)[1];
        assert!(
            (north + south).abs() < 1e-4,
            "asymmetric: {north} vs {south}"
        );
        assert!(north > 45.0, "mercator must stretch toward the poles");
    }

    #[test]
    fn mercator_cut_latitude_makes_the_world_square() {
        let y = WebMercator.project(0.0, MERCATOR_MAX_LATITUDE)[1];
        assert!((y - 180.0).abs() < 0.01, "expected ~180, got {y}");
    }
}
