struct Camera {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    haze: vec4<f32>,
    pixels: f32,
}
@group(0) @binding(0) var<uniform> cameras: array<Camera, 2>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec3<f32>,
}

fn growth(camera: Camera, position: vec3<f32>, scale: vec3<f32>) -> f32 {
    let matrix = camera.view_projection;
    let depth = (matrix * vec4<f32>(position, 1.0)).w;
    let down = length(vec3<f32>(matrix[0].y, matrix[1].y, matrix[2].y));
    let side = max(max(scale.x, scale.y), scale.z);
    let spans = side * down * camera.pixels / max(depth, 1e-6);
    return max(1.0 / max(spans, 1e-6), 1.0);
}

@vertex
fn vs_main(
    @builtin(view_index) view_index: u32,
    @location(0) vertex: vec3<f32>,
    @location(2) position: vec3<f32>,
    @location(3) scale: vec3<f32>,
    @location(4) color: vec3<f32>,
) -> VertexOutput {
    let camera = cameras[view_index];
    let grown = growth(Camera(mat4x4<f32>(vec4<f32>(1.0,0.0,0.0,0.0), vec4<f32>(0.0,1.0,0.0,0.0), vec4<f32>(0.0,0.0,1.0,0.0), vec4<f32>(position, 1.0)), vec4<f32>(0.0), vec4<f32>(0.0), scale.x), position, scale);
    var out: VertexOutput;
    let world = position + vertex * scale * grown;
    out.clip_position = camera.view_projection * vec4<f32>(world, 1.0);
    out.color = color / (grown * grown);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}
