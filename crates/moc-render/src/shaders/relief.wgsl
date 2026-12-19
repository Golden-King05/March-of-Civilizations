// The relief of the land: a picture laid over the whole world, in two ways.
//
// `fs_base` draws the picture as it is, under the land fill: the realistic map, whose sea and land are both in the
// picture, and over which the countries are tinted.
//
// `fs_shade` draws a grey shaded-relief picture so that it darkens and lightens what is under it: mountains cast
// their shadows over the colour of the land, wherever the land has been painted.

struct Camera {
    view_projection: mat4x4<f32>,
    viewport: vec2<f32>,
    border_width: f32,
    _padding: f32,
};

struct Relief {
    // The world the picture covers: minimum x and y, then maximum x and y.
    rect: vec4<f32>,
    // How much the shading is made of, and the grey a flat place has in the picture.
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> relief: Relief;
@group(1) @binding(1) var relief_texture: texture_2d<f32>;
@group(1) @binding(2) var relief_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let corner = corners[index];
    let world = vec2<f32>(
        mix(relief.rect.x, relief.rect.z, corner.x),
        mix(relief.rect.y, relief.rect.w, corner.y),
    );
    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(world, 0.0, 1.0);
    // The top of the picture is the north, which is the larger y.
    out.uv = vec2<f32>(corner.x, 1.0 - corner.y);
    return out;
}

@fragment
fn fs_base(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(relief_texture, relief_sampler, input.uv).rgb, 1.0);
}

@fragment
fn fs_shade(input: VertexOutput) -> @location(0) vec4<f32> {
    let grey = textureSample(relief_texture, relief_sampler, input.uv).r;
    // Flat ground leaves the colour as it was; a slope in shadow darkens it and one in light brightens it.
    let factor = clamp(1.0 + (grey - relief.params.y) * relief.params.x, 0.15, 1.35);
    return vec4<f32>(factor, factor, factor, 1.0);
}
