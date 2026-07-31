// Borders: line segments expanded into screen-space quads.
//
// Drawing borders as plain GPU lines would make them thin filaments when zoomed
// out and thick slabs when zoomed in, because line width is fixed in device
// pixels but the geometry is not. Instead each segment is one instance, and the
// vertex shader builds a quad around it whose width is measured in pixels after
// projection — so a border is the same weight at every zoom level.

struct Camera {
    view_projection: mat4x4<f32>,
    viewport: vec2<f32>,
    border_width: f32,
    _padding: f32,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> border_color: vec4<f32>;

struct InstanceInput {
    @location(0) start: vec2<f32>,
    @location(1) end: vec2<f32>,
};

// The six corners of the quad, as (along, across) signs. Two triangles:
// start-left, start-right, end-left / end-left, start-right, end-right.
const CORNERS = array<vec2<f32>, 6>(
    vec2<f32>(0.0,  1.0),
    vec2<f32>(0.0, -1.0),
    vec2<f32>(1.0,  1.0),
    vec2<f32>(1.0,  1.0),
    vec2<f32>(0.0, -1.0),
    vec2<f32>(1.0, -1.0),
);

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    instance: InstanceInput,
) -> @builtin(position) vec4<f32> {
    let start_clip = camera.view_projection * vec4<f32>(instance.start, 0.0, 1.0);
    let end_clip = camera.view_projection * vec4<f32>(instance.end, 0.0, 1.0);

    // The projection is orthographic, so w is 1 and clip space is already NDC.
    let half_viewport = camera.viewport * 0.5;
    let start_px = start_clip.xy * half_viewport;
    let end_px = end_clip.xy * half_viewport;

    var along = end_px - start_px;
    let length_px = length(along);
    if (length_px < 1e-6) {
        // A degenerate segment has no direction to build a quad from; pick an
        // arbitrary one so it collapses to a dot instead of producing NaNs
        // that would blow a hole in the border layer.
        along = vec2<f32>(1.0, 0.0);
    } else {
        along = along / length_px;
    }
    let across = vec2<f32>(-along.y, along.x);

    let corner = CORNERS[vertex_index];
    let position_px = mix(start_px, end_px, corner.x)
        + across * corner.y * camera.border_width * 0.5;

    return vec4<f32>(position_px / half_viewport, 0.0, 1.0);
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    return border_color;
}
