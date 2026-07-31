//! The world map camera: an orthographic 2D view with pan and zoom.
//!
//! Everything here is pure arithmetic with no GPU involvement, which is what
//! makes the interaction rules — clamping, zoom-to-cursor, fitting the world —
//! testable without a display.

use glam::{Mat4, Vec2};
use moc_geo::Bounds;

/// How much one notch of the scroll wheel scales the view.
const ZOOM_PER_NOTCH: f32 = 1.2;

/// Closest the camera may zoom in, as half the visible height in world units
/// (degrees of latitude). Roughly a 55 km tall view.
const MIN_HALF_HEIGHT: f32 = 0.25;

/// An orthographic camera over the projected world plane.
///
/// The view is described by its centre and half its visible height in world
/// units; width follows from the viewport's aspect ratio. Storing the vertical
/// extent rather than a unitless "zoom level" means the camera state is
/// directly meaningful — `half_height == 90.0` is exactly the whole world.
#[derive(Debug, Clone)]
pub struct Camera2d {
    center: Vec2,
    half_height: f32,
    viewport: Vec2,
    world: Bounds,
}

impl Camera2d {
    /// Creates a camera framing the whole world.
    pub fn new(world: Bounds, viewport_width: u32, viewport_height: u32) -> Self {
        let mut camera = Self {
            center: Vec2::ZERO,
            half_height: 1.0,
            viewport: Vec2::ONE,
            world,
        };
        camera.set_viewport(viewport_width, viewport_height);
        camera.fit_world();
        camera
    }

    pub fn center(&self) -> Vec2 {
        self.center
    }

    pub fn half_height(&self) -> f32 {
        self.half_height
    }

    pub fn half_width(&self) -> f32 {
        self.half_height * self.aspect()
    }

    /// Viewport aspect ratio, guarded against a zero-sized window — which
    /// Windows reports whenever the player minimises the game.
    pub fn aspect(&self) -> f32 {
        if self.viewport.y > 0.0 {
            self.viewport.x / self.viewport.y
        } else {
            1.0
        }
    }

    pub fn viewport(&self) -> Vec2 {
        self.viewport
    }

    pub fn set_viewport(&mut self, width: u32, height: u32) {
        // A minimised window reports 0x0; keeping at least one pixel avoids
        // dividing by zero throughout without special-casing every call site.
        self.viewport = Vec2::new(width.max(1) as f32, height.max(1) as f32);
        self.apply_limits();
    }

    /// Zooms out far enough to show the entire world and centres on it.
    pub fn fit_world(&mut self) {
        self.half_height = self.max_half_height();
        self.center = Vec2::from(self.world.center());
        self.apply_limits();
    }

    /// Frames a bounding box with a little margin around it.
    pub fn focus_on(&mut self, bounds: Bounds) {
        if bounds.is_empty() {
            return;
        }
        let [width, height] = bounds.size();
        // 20% margin so the focused feature is not flush against the edges.
        let needed_height = (height * 0.5).max(width * 0.5 / self.aspect()) * 1.2;
        self.half_height = needed_height.clamp(MIN_HALF_HEIGHT, self.max_half_height());
        self.center = Vec2::from(bounds.center());
        self.apply_limits();
    }

    /// Drags the map by a mouse movement in physical pixels.
    ///
    /// The camera moves opposite to the drag, so the world point under the
    /// cursor follows it — the map feels grabbed rather than pushed.
    pub fn pan_pixels(&mut self, delta_x: f32, delta_y: f32) {
        let world_per_pixel = self.world_per_pixel();
        self.center.x -= delta_x * world_per_pixel;
        // Screen y grows downward, world y grows upward.
        self.center.y += delta_y * world_per_pixel;
        self.apply_limits();
    }

    /// Zooms by `notches` of scroll wheel, keeping the world point under
    /// `cursor` in physical pixels pinned in place.
    ///
    /// Anchoring on the cursor is what makes zooming feel like a map rather
    /// than a slideshow: the player zooms toward what they are looking at
    /// instead of toward the screen centre.
    pub fn zoom_at(&mut self, notches: f32, cursor: Vec2) {
        let anchor_before = self.screen_to_world(cursor);

        let target = self.half_height / ZOOM_PER_NOTCH.powf(notches);
        self.half_height = target.clamp(MIN_HALF_HEIGHT, self.max_half_height());

        // Shift the centre so the anchor lands back under the cursor. Clamping
        // afterwards may still move it at the world edge, which is correct: the
        // alternative is scrolling past the edge of the map.
        let anchor_after = self.screen_to_world(cursor);
        self.center += anchor_before - anchor_after;
        self.apply_limits();
    }

    /// Zooms about the centre of the viewport.
    pub fn zoom(&mut self, notches: f32) {
        self.zoom_at(notches, self.viewport * 0.5);
    }

    /// Converts a physical-pixel position into world coordinates.
    pub fn screen_to_world(&self, position: Vec2) -> Vec2 {
        let ndc = Vec2::new(
            position.x / self.viewport.x * 2.0 - 1.0,
            // Screen y is measured downward from the top.
            1.0 - position.y / self.viewport.y * 2.0,
        );
        self.center + ndc * Vec2::new(self.half_width(), self.half_height)
    }

    /// Converts world coordinates into a physical-pixel position.
    pub fn world_to_screen(&self, world: Vec2) -> Vec2 {
        let offset = (world - self.center) / Vec2::new(self.half_width(), self.half_height);
        Vec2::new(
            (offset.x + 1.0) * 0.5 * self.viewport.x,
            (1.0 - offset.y) * 0.5 * self.viewport.y,
        )
    }

    /// World units covered by one physical pixel.
    pub fn world_per_pixel(&self) -> f32 {
        self.half_height * 2.0 / self.viewport.y
    }

    /// The world rectangle currently on screen.
    pub fn visible_bounds(&self) -> Bounds {
        let half = Vec2::new(self.half_width(), self.half_height);
        Bounds {
            min: (self.center - half).into(),
            max: (self.center + half).into(),
        }
    }

    /// The view-projection matrix for the GPU.
    ///
    /// `orthographic_rh` maps depth into 0..1, which is wgpu's convention;
    /// the `_gl` variant's -1..1 range would clip half the scene away.
    pub fn view_projection(&self) -> Mat4 {
        let half = Vec2::new(self.half_width(), self.half_height);
        let min = self.center - half;
        let max = self.center + half;
        Mat4::orthographic_rh(min.x, max.x, min.y, max.y, -1.0, 1.0)
    }

    /// Largest half-height that does not show empty space beyond the world.
    ///
    /// Fitting the world horizontally can demand a taller view than fitting it
    /// vertically — on a narrow window it does — so the limit is whichever is
    /// larger.
    fn max_half_height(&self) -> f32 {
        if self.world.is_empty() {
            return 90.0;
        }
        let [width, height] = self.world.size();
        (height * 0.5)
            .max(width * 0.5 / self.aspect())
            .max(MIN_HALF_HEIGHT)
    }

    /// Re-applies zoom and pan limits after any change to the view.
    fn apply_limits(&mut self) {
        self.half_height = self
            .half_height
            .clamp(MIN_HALF_HEIGHT, self.max_half_height());

        if self.world.is_empty() {
            return;
        }

        // On each axis: if the world is wider than the view, keep the view
        // inside it; if the view is wider than the world, centre on the world
        // so it cannot drift off to one side.
        let half = Vec2::new(self.half_width(), self.half_height);
        let min = Vec2::from(self.world.min);
        let max = Vec2::from(self.world.max);

        self.center.x = if max.x - min.x > half.x * 2.0 {
            self.center.x.clamp(min.x + half.x, max.x - half.x)
        } else {
            (min.x + max.x) * 0.5
        };
        self.center.y = if max.y - min.y > half.y * 2.0 {
            self.center.y.clamp(min.y + half.y, max.y - half.y)
        } else {
            (min.y + max.y) * 0.5
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The equirectangular world: 360 wide, 180 tall.
    fn world() -> Bounds {
        Bounds {
            min: [-180.0, -90.0],
            max: [180.0, 90.0],
        }
    }

    fn camera() -> Camera2d {
        Camera2d::new(world(), 1920, 1080)
    }

    #[test]
    fn starts_framing_the_whole_world() {
        let camera = camera();
        let visible = camera.visible_bounds();
        assert!(visible.min[0] <= -180.0 && visible.max[0] >= 180.0);
        assert!(visible.min[1] <= -90.0 && visible.max[1] >= 90.0);
        assert_eq!(camera.center(), Vec2::ZERO);
    }

    #[test]
    fn screen_and_world_conversions_are_inverses() {
        let mut camera = camera();
        camera.zoom(3.0);
        for point in [
            Vec2::new(0.0, 0.0),
            Vec2::new(1920.0, 1080.0),
            Vec2::new(960.0, 540.0),
            Vec2::new(123.0, 456.0),
        ] {
            let roundtrip = camera.world_to_screen(camera.screen_to_world(point));
            assert!(
                (roundtrip - point).length() < 0.01,
                "{point} came back as {roundtrip}"
            );
        }
    }

    #[test]
    fn viewport_centre_maps_to_camera_centre() {
        let mut camera = camera();
        camera.zoom(2.0);
        camera.pan_pixels(120.0, -80.0);
        let centre = camera.screen_to_world(Vec2::new(960.0, 540.0));
        assert!((centre - camera.center()).length() < 0.001);
    }

    #[test]
    fn zooming_holds_the_point_under_the_cursor() {
        // This is the property that makes zooming feel like a map; without it
        // the world slides away from wherever the player is pointing.
        let mut camera = camera();
        let cursor = Vec2::new(400.0, 300.0);
        let before = camera.screen_to_world(cursor);
        camera.zoom_at(4.0, cursor);
        let after = camera.screen_to_world(cursor);
        assert!(
            (before - after).length() < 0.01,
            "anchor drifted from {before} to {after}"
        );
    }

    #[test]
    fn dragging_moves_the_map_with_the_cursor() {
        let mut camera = camera();
        camera.zoom(4.0); // zoom in so panning is not clamped away
        let cursor = Vec2::new(800.0, 400.0);
        let grabbed = camera.screen_to_world(cursor);

        let (dx, dy) = (60.0, -35.0);
        camera.pan_pixels(dx, dy);

        // The world point that was grabbed must now sit under the moved cursor.
        let under_cursor = camera.screen_to_world(cursor + Vec2::new(dx, dy));
        assert!(
            (grabbed - under_cursor).length() < 0.01,
            "grabbed {grabbed}, now under cursor {under_cursor}"
        );
    }

    #[test]
    fn panning_cannot_leave_the_world() {
        let mut camera = camera();
        camera.zoom(6.0);
        for _ in 0..500 {
            camera.pan_pixels(500.0, 500.0);
        }
        let visible = camera.visible_bounds();
        assert!(visible.min[0] >= -180.1, "ran off the west edge");
        assert!(visible.min[1] >= -90.1, "ran off the south edge");

        for _ in 0..1000 {
            camera.pan_pixels(-500.0, -500.0);
        }
        let visible = camera.visible_bounds();
        assert!(visible.max[0] <= 180.1, "ran off the east edge");
        assert!(visible.max[1] <= 90.1, "ran off the north edge");
    }

    #[test]
    fn zoom_is_bounded_in_both_directions() {
        let mut camera = camera();
        for _ in 0..200 {
            camera.zoom(1.0);
        }
        assert!(camera.half_height() >= MIN_HALF_HEIGHT - 1e-6);
        assert!(camera.half_height().is_finite());

        for _ in 0..400 {
            camera.zoom(-1.0);
        }
        // Zoomed all the way out, the whole world is visible and further zoom
        // does nothing. The view may be taller than the world's 180 degrees:
        // on a 16:9 window, fitting the world's width requires it.
        let visible = camera.visible_bounds();
        assert!(
            visible.min[0] <= -180.0
                && visible.max[0] >= 180.0
                && visible.min[1] <= -90.0
                && visible.max[1] >= 90.0,
            "world not fully visible when zoomed out: {visible:?}"
        );
        let settled = camera.half_height();
        camera.zoom(-10.0);
        assert_eq!(camera.half_height(), settled, "zoom-out is not bounded");
    }

    #[test]
    fn a_narrow_window_still_fits_the_whole_world() {
        // On a tall, narrow window, fitting the world's width needs a taller
        // view than fitting its height; the limit must follow the wider need.
        let mut camera = Camera2d::new(world(), 600, 1400);
        camera.fit_world();
        let visible = camera.visible_bounds();
        assert!(
            visible.min[0] <= -180.0 && visible.max[0] >= 180.0,
            "world clipped horizontally: {visible:?}"
        );
    }

    #[test]
    fn a_minimised_window_does_not_produce_nonsense() {
        // Windows reports 0x0 on minimise; every derived value must stay finite.
        let mut camera = camera();
        camera.set_viewport(0, 0);
        assert!(camera.aspect().is_finite() && camera.aspect() > 0.0);
        assert!(camera.world_per_pixel().is_finite());
        let matrix = camera.view_projection();
        assert!(matrix.to_cols_array().iter().all(|v| v.is_finite()));
    }

    #[test]
    fn view_projection_maps_the_visible_corners_to_clip_space() {
        let mut camera = camera();
        camera.zoom(2.0);
        let matrix = camera.view_projection();
        let visible = camera.visible_bounds();

        let bottom_left = matrix * glam::Vec4::new(visible.min[0], visible.min[1], 0.0, 1.0);
        let top_right = matrix * glam::Vec4::new(visible.max[0], visible.max[1], 0.0, 1.0);
        assert!((bottom_left.x + 1.0).abs() < 1e-4, "got {}", bottom_left.x);
        assert!((bottom_left.y + 1.0).abs() < 1e-4, "got {}", bottom_left.y);
        assert!((top_right.x - 1.0).abs() < 1e-4, "got {}", top_right.x);
        assert!((top_right.y - 1.0).abs() < 1e-4, "got {}", top_right.y);
    }

    #[test]
    fn focusing_frames_a_feature_with_margin() {
        let mut camera = camera();
        let target = Bounds {
            min: [-10.0, 40.0],
            max: [10.0, 60.0],
        };
        camera.focus_on(target);

        let visible = camera.visible_bounds();
        assert!(
            visible.min[0] <= target.min[0]
                && visible.max[0] >= target.max[0]
                && visible.min[1] <= target.min[1]
                && visible.max[1] >= target.max[1],
            "target {target:?} not fully visible in {visible:?}"
        );
        // And it must actually be zoomed in, not left showing the whole world.
        assert!(visible.size()[1] < 90.0);
    }

    #[test]
    fn focusing_on_nothing_leaves_the_view_alone() {
        let mut camera = camera();
        camera.zoom(3.0);
        let before = camera.visible_bounds();
        camera.focus_on(Bounds::EMPTY);
        assert_eq!(camera.visible_bounds(), before);
    }

    #[test]
    fn resizing_keeps_the_view_valid() {
        let mut camera = camera();
        camera.zoom(5.0);
        for (width, height) in [(3840, 2160), (800, 600), (1, 1), (2560, 1080)] {
            camera.set_viewport(width, height);
            let visible = camera.visible_bounds();
            assert!(
                visible.min[0] >= -180.1
                    && visible.max[0] <= 180.1
                    && visible.min[1] >= -90.1
                    && visible.max[1] <= 90.1,
                "{width}x{height} left the view outside the world: {visible:?}"
            );
        }
    }
}
