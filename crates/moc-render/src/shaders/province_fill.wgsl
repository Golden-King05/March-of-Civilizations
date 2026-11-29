// Province fill: one draw call for every province, with an optional stripe colour.
//
// Each province has a fill colour and, optionally, one stripe colour. The stripe
// is how the culture map shows a second culture that holds a close second place or
// that leaves the leader short of a majority: widely spaced lines of that
// culture's colour laid across the leader's. They are drawn in screen space, so
// they keep one weight and spacing at every zoom instead of swelling into blocks
// up close and into noise far away.

struct Camera {
    view_projection: mat4x4<f32>,
    viewport: vec2<f32>,
    border_width: f32,
    _padding: f32,
};

// The stripe colour's alpha is not opacity but coverage: the fraction of each
// stripe period it fills. Zero means no stripe.
struct Entry {
    primary: vec4<f32>,
    stripe: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<storage, read> entries: array<Entry>;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) province: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) @interpolate(flat) primary: vec4<f32>,
    @location(1) @interpolate(flat) stripe: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_projection * vec4<f32>(input.position, 0.0, 1.0);

    if (input.province < arrayLength(&entries)) {
        let entry = entries[input.province];
        out.primary = entry.primary;
        out.stripe = entry.stripe;
    } else {
        // A mismatch between the mesh and the colour buffer: unmistakable magenta.
        out.primary = vec4<f32>(1.0, 0.0, 1.0, 1.0);
        out.stripe = vec4<f32>(0.0);
    }
    return out;
}

// Pixels from one stripe to the next. Wide enough that each line reads as a line
// of the second culture's colour rather than as a texture.
const PERIOD: f32 = 20.0;

// How much of this pixel a stripe of the given coverage covers, 0 to 1, with a
// one-pixel soft edge so the lines are not jagged.
fn stripe(phase: f32, coverage: f32) -> f32 {
    let t = fract(phase / PERIOD);
    let edge = 1.0 / PERIOD;
    return 1.0 - smoothstep(coverage - edge, coverage + edge, t);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    var color = input.primary.rgb;
    var alpha = input.primary.a;
    if (input.stripe.a > 0.0) {
        let p = input.clip_position.xy;
        let on = stripe(p.x + p.y, input.stripe.a);
        color = mix(color, input.stripe.rgb, on);
        alpha = mix(alpha, min(input.primary.a + 0.3, 1.0), on);
    }
    return vec4<f32>(color, alpha);
}
