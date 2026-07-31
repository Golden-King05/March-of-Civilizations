// Land fill: one draw call for the whole world.
//
// Each vertex carries the index of the feature it belongs to, and the colour is
// read from a storage buffer indexed by it. Recolouring a country — a border
// change, switching map mode — is then a small write to that buffer rather than
// a rebuild of a multi-megabyte vertex buffer.

struct Camera {
    view_projection: mat4x4<f32>,
    viewport: vec2<f32>,
    // Screen-space border width in pixels; unused here, present because the
    // land and border passes share one camera uniform.
    border_width: f32,
    _padding: f32,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<storage, read> feature_colors: array<vec4<f32>>;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) feature: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(input.position, 0.0, 1.0);

    // Guard the lookup: a mismatch between the mesh and the colour buffer would
    // otherwise be undefined behaviour on some backends. Out-of-range features
    // fall back to opaque magenta, which is unmistakable on screen.
    if (input.feature < arrayLength(&feature_colors)) {
        out.color = feature_colors[input.feature];
    } else {
        out.color = vec4<f32>(1.0, 0.0, 1.0, 1.0);
    }
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
