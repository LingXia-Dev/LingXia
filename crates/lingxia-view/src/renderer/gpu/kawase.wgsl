// Dual Kawase Blur (5-tap downsample + 8-tap upsample).
// params.xy = half_src_texel * offset; params.zw = inv_dst_size.
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> params: vec4<f32>;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn downsample(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy * params.zw;
    let hp = params.xy;
    var sum = textureSampleLevel(source, linear_sampler, uv, 0.0) * 4.0;
    sum = sum + textureSampleLevel(source, linear_sampler, uv - hp, 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + hp, 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(hp.x, -hp.y), 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(-hp.x, hp.y), 0.0);
    return sum * 0.125;
}

@fragment
fn upsample(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy * params.zw;
    let hp = params.xy;
    var sum = textureSampleLevel(source, linear_sampler, uv + vec2<f32>(-hp.x * 2.0, 0.0), 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(-hp.x, hp.y), 0.0) * 2.0;
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(0.0, hp.y * 2.0), 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(hp.x, hp.y), 0.0) * 2.0;
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(hp.x * 2.0, 0.0), 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(hp.x, -hp.y), 0.0) * 2.0;
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(0.0, -hp.y * 2.0), 0.0);
    sum = sum + textureSampleLevel(source, linear_sampler, uv + vec2<f32>(-hp.x, -hp.y), 0.0) * 2.0;
    return sum / 12.0;
}
