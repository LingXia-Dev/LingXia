// NV12 (limited range) to RGB for a decoded stream frame. `crop` is the visible area's origin
// in the coded picture; `matrix` is 1 for BT.709, 0 for BT.601.
struct Params {
    crop: vec2<u32>,
    matrix: u32,
    _pad: u32,
}

@group(0) @binding(0) var luma: texture_2d<f32>;
@group(0) @binding(1) var chroma: texture_2d<f32>;
@group(0) @binding(2) var<uniform> params: Params;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<u32>(position.xy) + params.crop;
    let y = (textureLoad(luma, vec2<i32>(at), 0).r * 255.0 - 16.0) / 219.0;
    let uv = (textureLoad(chroma, vec2<i32>(at / 2u), 0).rg * 255.0 - 128.0) / 224.0;
    var rgb: vec3<f32>;
    if (params.matrix == 1u) {
        rgb = vec3<f32>(y + 1.5748 * uv.y, y - 0.1873 * uv.x - 0.4681 * uv.y, y + 1.8556 * uv.x);
    } else {
        rgb = vec3<f32>(y + 1.402 * uv.y, y - 0.3441 * uv.x - 0.7141 * uv.y, y + 1.772 * uv.x);
    }
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
