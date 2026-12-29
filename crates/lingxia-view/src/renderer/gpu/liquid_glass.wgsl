// Liquid Glass fragment shader.
// Features:
//  - Rounded rectangle SDF + polynomial smin liquid fusion (up to 8 shapes)
//  - Soft elevation shadow and an edge hairline in the same single pass
//  - Convex-dome magnification + pronounced Snell bevel refraction + prismatic RGB dispersion
//  - Ultra-clear Dual-Kawase micro-frost + Rec.709 vibrancy
//  - Razor-thin 1px directional Fresnel specular rim (studio + 45% pointer leaning)
//  - 120Hz radial Press Glow (internal caustic pulse on tap/click)

struct GlassShape {
    // Relative to capture region origin: (cx, cy, hx, hy) in device px.
    center_half: vec4<f32>,
    // Per-corner radii (tl, tr, br, bl) in device px.
    radii: vec4<f32>,
}

struct GlassUniforms {
    // (capture_w, capture_h, 1/capture_w, 1/capture_h)
    capture_inv_size: vec4<f32>,
    // (light_x, light_y, merge_k, shape_count)
    light_merge_count: vec4<f32>,
    // (refraction, dispersion, edge_width, saturation)
    optics: vec4<f32>,
    // (tint_r, tint_g, tint_b, tint_opacity)
    tint_color: vec4<f32>,
    // (rim_r, rim_g, rim_b, rim_intensity)
    rim_color: vec4<f32>,
    // (press_x, press_y, glow_radius_px, glow_intensity)
    press_glow: vec4<f32>,
    shapes: array<GlassShape, 8>,
    // (text floor, text ceiling, 1 for a held thumb's lens, unused)
    legibility: vec4<f32>,
    // Device pixels per logical unit, live pointer weight, how much of a lens the selected cell is, 1 for host chrome.
    metrics: vec4<f32>,
    // Sliding selected cell's centre and half extents in capture pixels. Zero at rest.
    selection: vec4<f32>,
}

@group(0) @binding(0) var sharp_bg: texture_2d<f32>;
@group(0) @binding(1) var blur_bg: texture_2d<f32>;
@group(0) @binding(2) var bg_sampler: sampler;
@group(0) @binding(3) var<uniform> params: GlassUniforms;

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn sd_rounded_box(pos: vec2<f32>, shape: GlassShape) -> f32 {
    let p = pos - shape.center_half.xy;
    let b = shape.center_half.zw;
    let top_r = select(shape.radii.x, shape.radii.y, p.x > 0.0);
    let bot_r = select(shape.radii.w, shape.radii.z, p.x > 0.0);
    let r = min(select(top_r, bot_r, p.y > 0.0), min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(r);
    let outside = max(q, vec2<f32>(0.0));
    return min(max(q.x, q.y), 0.0) + length(outside) - r;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if (k <= 0.0001) {
        return min(a, b);
    }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// Smooth-bevel variant with effective corner radius >= min_r so the entire bevel
// zone (-edge_w..0) stays strictly outside the interior miter diagonal (q.x == q.y),
// giving a C-smooth normal and bevel depth with zero 45-degree creases or plateaus.
fn sd_rounded_box_smooth_normal(pos: vec2<f32>, shape: GlassShape, min_r: f32) -> f32 {
    let p = pos - shape.center_half.xy;
    let b = shape.center_half.zw;
    let blend = max(min_r, 8.0 * params.metrics.x);
    let tx = smoothstep(-blend, blend, p.x);
    let ty = smoothstep(-blend, blend, p.y);
    let top_r = mix(shape.radii.x, shape.radii.y, tx);
    let bot_r = mix(shape.radii.w, shape.radii.z, tx);
    let raw_r = mix(top_r, bot_r, ty);
    let r = min(max(raw_r, min_r), min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(r);
    let outside = max(q, vec2<f32>(0.0));
    return min(max(q.x, q.y), 0.0) + length(outside) - r;
}

fn scene_sdf(pos: vec2<f32>) -> f32 {
    let count = clamp(u32(params.light_merge_count.w + 0.5), 1u, 8u);
    let k = params.light_merge_count.z;
    var d = sd_rounded_box(pos, params.shapes[0]);
    for (var i: u32 = 1u; i < count; i = i + 1u) {
        let di = sd_rounded_box(pos, params.shapes[i]);
        d = smin(d, di, k);
    }
    return d;
}

fn scene_sdf_smooth(pos: vec2<f32>, k_in: f32) -> f32 {
    let count = clamp(u32(params.light_merge_count.w + 0.5), 1u, 8u);
    let k = max(params.light_merge_count.z, 0.0);
    var d = sd_rounded_box_smooth_normal(pos, params.shapes[0], k_in);
    for (var i: u32 = 1u; i < count; i = i + 1u) {
        let di = sd_rounded_box_smooth_normal(pos, params.shapes[i], k_in);
        d = smin(d, di, k);
    }
    return d;
}

// How far the glass stands off the page, by its short half: 0 for a control or a bar, 1 for a menu
// or a dialog. `GlassShape::elevation_alpha` follows the same curve.
fn raised() -> f32 {
    let half_size = params.shapes[0].center_half.zw;
    return smoothstep(34.0, 48.0, min(half_size.x, half_size.y) / params.metrics.x);
}

// The edge of a Gaussian shadow at `distance` out from its box, 0.5 * erfc(d / (sigma * sqrt 2)).
fn soft_edge(distance: f32, sigma: f32) -> f32 {
    return 0.5 * (1.0 - tanh(0.8 * distance / sigma));
}

// Measured from the system's glass: a control's shadow is barely there and a panel's is wide and
// soft; on both a hairline outside the edge, stronger at the sides, is what holds it on white.
fn shadow_alpha(pos: vec2<f32>, d: f32) -> f32 {
    let scale = params.metrics.x;
    let up = raised();
    let below = scene_sdf(pos - vec2<f32>(0.0, mix(4.0, 8.0, up) * scale)) / scale;
    let far = max(d, 0.0) / scale;
    let soft = mix(0.012, 0.13, up) * soft_edge(below, mix(4.0, 11.0, up)) * (1.0 - smoothstep(18.0, 28.0, far));
    // Whole device pixels: a thinner line would come and go with where the edge lands.
    let width = max(1.0, 0.5 * scale);
    let side = scene_sdf(pos + vec2<f32>(0.5, 0.0)) - scene_sdf(pos - vec2<f32>(0.5, 0.0));
    let line = mix(0.09, 0.25, side * side) * (1.0 - smoothstep(width - 0.3, width + 0.7, d));
    return 1.0 - (1.0 - soft) * (1.0 - line);
}

// A lens floats clear of the page: its shadow falls below it and leaves the sides alone.
fn lens_shadow_alpha(pos: vec2<f32>) -> f32 {
    let scale = params.metrics.x;
    let below = scene_sdf(pos - vec2<f32>(0.0, 5.0 * scale)) / scale;
    return 0.09 * 0.5 * (1.0 - tanh(0.8 * below / 3.0));
}

// The system's held thumb: clear in the middle, the page bent along the rim, shaded under its top, and closed by a line that is dark on a light page and light on a dark one.
fn lens_rgb(pos: vec2<f32>, d: f32, n: vec2<f32>, half_span: f32) -> vec3<f32> {
    let scale = params.metrics.x;
    let inv_size = params.capture_inv_size.zw;
    // Measured from the system's: the page shrinks a little halfway out, and near the edge folds
    // back, so what is inside flares out along it. The two overlap: a gap between them shows as a
    // corner in a switch's track.
    let t = clamp(1.0 + d / half_span, 0.0, 1.0);
    let shrink = 0.22 * tanh(7.0 * t * t * t);
    let fold = max(t - 0.72, 0.0) / 0.28;
    let pull = n * (half_span * (shrink - 0.72 * pow(fold, 1.6)));
    let near = vec2<f32>(0.5) * inv_size;
    let far = vec2<f32>(1.0) - near;
    var rgb = vec3<f32>(
        textureSampleLevel(sharp_bg, bg_sampler, clamp((pos + pull * 1.01) * inv_size, near, far), 0.0).r,
        textureSampleLevel(sharp_bg, bg_sampler, clamp((pos + pull) * inv_size, near, far), 0.0).g,
        textureSampleLevel(sharp_bg, bg_sampler, clamp((pos + pull * 0.99) * inv_size, near, far), 0.0).b,
    );
    let shape = params.shapes[0].center_half;
    let y = (pos.y - shape.y) / shape.w;
    rgb *= 1.0 - 0.085 * smoothstep(-1.0, -0.45, y) * (1.0 - smoothstep(-0.45, 0.0, y));
    let inset = d / scale;
    rgb += vec3<f32>(0.08 * smoothstep(-2.4, -1.5, inset) * (1.0 - smoothstep(-1.5, -0.9, inset)));
    let line = smoothstep(-1.3, -0.8, inset);
    let light = smoothstep(0.05, 0.3, dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let edge = mix(rgb + vec3<f32>(0.2), rgb * 0.72, light);
    return clamp(mix(rgb, edge, line), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pos = position.xy;
    let scale = params.metrics.x;
    let d = scene_sdf(pos);

    if (d >= 0.70) {
        if (params.legibility.z > 0.5) {
            let la = lens_shadow_alpha(pos);
            if (la <= 0.002) {
                discard;
            }
            return vec4<f32>(0.0, 0.0, 0.0, la);
        }
        let sa = shadow_alpha(pos, d);
        if (sa <= 0.002) {
            discard;
        }
        return vec4<f32>(0.0, 0.0, 0.0, sa);
    }

    let coverage = 1.0 - smoothstep(-0.65, 0.70, d);
    // 1. Outward 2D SDF normal via C-smooth interior field (eliminates 45-deg corner miter seams).
    // Optical thickness follows the short axis, so a long row of small
    // capsules stays as thin as each member while their edges merge.
    let half_size = params.shapes[0].center_half.zw;
    var half_span = min(half_size.x, half_size.y);
    // Smooth softmax-weighted lens center across shapes (eliminates Voronoi seam in smin bridges).
    let shape_count = clamp(u32(params.light_merge_count.w + 0.5), 1u, 8u);
    var lens_center = params.shapes[0].center_half.xy;
    if (shape_count > 1u) {
        var best_d = sd_rounded_box(pos, params.shapes[0]);
        for (var si: u32 = 1u; si < shape_count; si = si + 1u) {
            best_d = min(best_d, sd_rounded_box(pos, params.shapes[si]));
        }
        let w_scale = max(params.light_merge_count.z * 0.65, 10.0 * scale);
        var w_sum = 0.0;
        var weighted_span = 0.0;
        var weighted_center = vec2<f32>(0.0, 0.0);
        for (var si: u32 = 0u; si < shape_count; si = si + 1u) {
            let ds = sd_rounded_box(pos, params.shapes[si]);
            let w = exp(-max(ds - best_d, 0.0) / w_scale);
            let extent = params.shapes[si].center_half.zw;
            weighted_span += min(extent.x, extent.y) * w;
            weighted_center = weighted_center + params.shapes[si].center_half.xy * w;
            w_sum = w_sum + w;
        }
        half_span = weighted_span / max(w_sum, 0.0001);
        lens_center = weighted_center / max(w_sum, 0.0001);
    }

    let recipe_width = max(params.optics.z, 1.0);
    let thickness = smoothstep(0.75, 4.0, half_span / recipe_width);
    let edge_w = max(1.0, min(half_span * 0.8, recipe_width * mix(0.85, 1.12, thickness)));
    let k_in = max(edge_w * 1.2, 14.0 * scale);
    let d_bevel = scene_sdf_smooth(pos, k_in);
    let eps = 1.25 * scale;
    let gx = scene_sdf_smooth(pos + vec2<f32>(eps, 0.0), k_in) - scene_sdf_smooth(pos - vec2<f32>(eps, 0.0), k_in);
    let gy = scene_sdf_smooth(pos + vec2<f32>(0.0, eps), k_in) - scene_sdf_smooth(pos - vec2<f32>(0.0, eps), k_in);
    let g_len = length(vec2<f32>(gx, gy));
    let n = select(vec2<f32>(0.0, -1.0), vec2<f32>(gx, gy) / g_len, g_len > 0.0001);

    if (params.legibility.z > 0.5) {
        let below = (1.0 - coverage) * lens_shadow_alpha(pos);
        return vec4<f32>(lens_rgb(pos, d, n, half_span) * coverage, coverage + below);
    }

    let inv_size = params.capture_inv_size.zw;
    let uv = pos * inv_size;

    // 2. Convex dome magnification + smooth Snell meniscus refraction + RGB dispersion.
    let rim_t = clamp(1.0 + d_bevel / edge_w, 0.0, 1.0); // 0 in interior, 1 at boundary
    let dome_h = sqrt(max(1.0 - rim_t * rim_t, 0.0));
    let lens_uv = lens_center * inv_size;
    let mag = params.optics.x * mix(0.24, 0.12, thickness) * dome_h;
    let mag_uv = lens_uv + (uv - lens_uv) / (1.0 + mag);

    let lens_slope = pow(rim_t, 1.65);
    let offset_px = lens_slope * params.optics.x * edge_w * 2.2;
    let offset_uv = n * offset_px * inv_size;
    let disp = params.optics.y * 1.5;

    let uv_r = clamp(mag_uv - offset_uv * (1.0 + disp), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv_g = clamp(mag_uv - offset_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let uv_b = clamp(mag_uv - offset_uv * (1.0 - disp), vec2<f32>(0.0), vec2<f32>(1.0));

    // 3. Crystal-clear micro-frost interior blended with smooth refracted Snell bevel.
    var blur_uv = clamp(mag_uv - offset_uv * 0.55, vec2<f32>(0.0), vec2<f32>(1.0));
    // The native indicator and its optics share a frame. Bend only the backdrop, never
    // the native glyphs. A capsule is a disk swept along its longer axis.
    var glint = 0.0;
    let cell = params.selection;
    let delta = pos - cell.xy;
    if (params.metrics.z > 0.0 && all(abs(delta) < cell.zw)) {
        let radius = min(cell.z, cell.w);
        let spine = cell.zw - vec2<f32>(radius);
        let radial = delta - clamp(delta, -spine, spine);
        let dist = length(radial);
        let depth = radius - dist;
        let normal = radial / max(dist, 0.001);
        let bevel = min(7.0 * scale, radius * 0.4);
        let slope = 1.0 - smoothstep(0.0, bevel, depth);
        let inside = smoothstep(0.0, max(1.0, scale), depth) * params.metrics.z;
        let bend = delta * 0.075 + normal * (slope * bevel * 0.88);
        blur_uv = clamp(uv - bend * inside * inv_size, vec2<f32>(0.0), vec2<f32>(1.0));
        let sun = dot(normal, vec2<f32>(-0.6, -0.8));
        glint = inside * slope * (0.16 * pow(max(sun, 0.0), 4.0) - 0.075 * max(-sun, 0.0));
    }
    let blurred = textureSampleLevel(blur_bg, bg_sampler, blur_uv, 0.0);
    // The system's glass is a wide blur with a faint, barely softened image of the page in it.
    let soft = 1.5 * scale * inv_size;
    let ghost = 0.25 * (textureSampleLevel(sharp_bg, bg_sampler, blur_uv + vec2<f32>(soft.x, soft.y * 0.4), 0.0).rgb
        + textureSampleLevel(sharp_bg, bg_sampler, blur_uv + vec2<f32>(-soft.x, -soft.y * 0.4), 0.0).rgb
        + textureSampleLevel(sharp_bg, bg_sampler, blur_uv + vec2<f32>(-soft.x * 0.4, soft.y), 0.0).rgb
        + textureSampleLevel(sharp_bg, bg_sampler, blur_uv + vec2<f32>(soft.x * 0.4, -soft.y), 0.0).rgb);
    let body_rgb = mix(blurred.rgb, ghost, 0.23);
    var base_rgb = body_rgb;
    // Chrome uses its own refracted blur sample, without colour fringes.
    if (params.metrics.w < 0.5) {
        let refracted_blur = vec3<f32>(
            textureSampleLevel(blur_bg, bg_sampler, uv_r, 0.0).r,
            textureSampleLevel(blur_bg, bg_sampler, uv_g, 0.0).g,
            textureSampleLevel(blur_bg, bg_sampler, uv_b, 0.0).b,
        );
        let refracted_sharp = vec3<f32>(
            textureSampleLevel(sharp_bg, bg_sampler, uv_r, 0.0).r,
            textureSampleLevel(sharp_bg, bg_sampler, uv_g, 0.0).g,
            textureSampleLevel(sharp_bg, bg_sampler, uv_b, 0.0).b,
        );
        // Reject high-frequency glyph contrast (|sharp - blur|) so text lines beneath a
        // Popover/ActionSheet/Dialog bevel never stretch into rainbow zebra streaks.
        let hf_diff = length(refracted_sharp - refracted_blur);
        let sharp_keep = (1.0 - smoothstep(0.05, 0.20, hf_diff)) * mix(0.22, 0.08, thickness);
        let refracted = mix(refracted_blur, refracted_sharp, sharp_keep);
        let bevel_mix = smoothstep(0.10, 0.88, rim_t) * 0.88;
        base_rgb = mix(body_rgb, refracted, bevel_mix);
    }

    // Rec.709 vibrancy boost.
    let luma_base = dot(base_rgb, vec3<f32>(0.213, 0.715, 0.072));
    base_rgb = clamp(
        vec3<f32>(luma_base) + params.optics.w * (base_rgb - vec3<f32>(luma_base)),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );

    // 4. Polarity-aware adaptive legibility. The face is flat up to its rim, as the system's is.
    let bg_luma = dot(blurred.rgb, vec3<f32>(0.213, 0.715, 0.072));
    let floor_srgb = params.legibility.x;
    let ceiling_srgb = params.legibility.y;
    let rim_intensity = params.rim_color.a * (1.0 - 0.20 * smoothstep(0.62, 1.0, bg_luma)
        + 0.25 * (1.0 - smoothstep(0.0, 0.32, bg_luma)));
    let tinted = mix(base_rgb, params.tint_color.rgb, params.tint_color.a);

    let rim_line = 1.0 - smoothstep(0.0, 0.95, abs(d + 0.75));
    var final_rgb: vec3<f32>;
    if (params.metrics.w > 0.5) {
        // A line along the top and bottom that fades inwards and is gone at the sides; no body
        // ring, sheen or pointer glare.
        let lit = n.y * n.y * n.y * n.y * exp(-max(-d - 0.5, 0.0) / (0.85 * scale));
        final_rgb = clamp(tinted + params.rim_color.rgb * (params.rim_color.a * lit),
            vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        // 5. Razor-thin directional Fresnel rim (0.5pt crisp arc, NO 360-degree white neon blowout).
        let light_vec = params.light_merge_count.xy - pos;
        let light_len = length(light_vec);
        let to_light = select(vec2<f32>(-0.62, -0.78), light_vec / light_len, light_len > 0.001);
        let ndl = dot(n, to_light);
        let studio_dir = normalize(vec2<f32>(-0.62, -0.78));
        let studio_ndl = dot(n, studio_dir);

        // Sharp directional specular lobes (top-left key + subtle bottom-right bounce).
        let studio_spec = pow(max(studio_ndl, 0.0), 3.2) * 0.92 + pow(max(-studio_ndl, 0.0), 4.0) * 0.38;
        let pointer_spec = pow(max(ndl, 0.0), 2.6) * 1.05 + pow(max(-ndl, 0.0), 3.6) * 0.36;
        // Keep distant controls still while the user drags or scrolls elsewhere.
        let proximity = params.metrics.y * (1.0 - smoothstep(65.0, 260.0, light_len / scale));
        let directional = mix(studio_spec, pointer_spec, 0.45 * proximity);
        let grazing_ambient = 0.05;

        // Soft 4pt inner caustic bevel sheen only on the lit arcs.
        let inner_bevel = smoothstep(-4.5, -0.8, d / scale) * (1.0 - smoothstep(-0.8, 0.1, d / scale));

        let outer_spec = rim_line * rim_intensity * (directional + grazing_ambient);
        let inner_spec = inner_bevel * rim_intensity * directional * 0.22;
        // Soft silky pointer glare pool gliding across the glass face under the cursor.
        let ptr_dist = light_len / (130.0 * scale);
        let ptr_sheen = exp(-ptr_dist * ptr_dist) * rim_intensity * 0.16 * proximity;

        final_rgb = clamp(
            tinted + params.rim_color.rgb * (outer_spec + inner_spec + ptr_sheen),
            vec3<f32>(0.0),
            vec3<f32>(1.0),
        );

        // 6. 120Hz Press Glow (internal caustic pulse on tap/click).
        if (params.press_glow.w > 0.001) {
            let gp = length(pos - params.press_glow.xy) / max(params.press_glow.z, 1.0);
            // Spread a weaker reflection through fused neighbors as the pulse grows.
            let spread = smoothstep(0.0, max(edge_w * 5.0, 1.0), params.press_glow.z);
            let bridge = select(0.0, 0.20 * spread, shape_count > 1u && params.light_merge_count.z > 0.0);
            let glow = (1.0 - smoothstep(200.0,260.0,length(pos - params.press_glow.xy) / scale)) * mix(exp(-gp * gp * 2.2), exp(-gp * gp * 0.85), bridge) * params.press_glow.w;
            final_rgb = clamp(
                final_rgb + vec3<f32>(1.0, 0.99, 0.97) * (glow * (0.35 + rim_t * 0.45)),
                vec3<f32>(0.0),
                vec3<f32>(1.0),
            );
        }
    }
    final_rgb = clamp(final_rgb + vec3<f32>(glint), vec3<f32>(0.0), vec3<f32>(1.0));

    // Protect the interior after highlights and press feedback. The sRGB transfer
    // curve is convex, so weighted sRGB bounds linear luminance from below.
    let brightness = dot(final_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let lift = max(floor_srgb - brightness, 0.0) / max(1.0 - brightness, 0.0001);
    var single_ink = mix(final_rgb, vec3<f32>(1.0), lift);
    // Under light ink bound the luminance itself: a bound on each channel would turn a saturated
    // page, or an accent, nearly black.
    if (ceiling_srgb < 1.0) {
        let light = srgb_to_linear(final_rgb);
        let limit = srgb_to_linear(vec3<f32>(ceiling_srgb)).x;
        let dimmed = min(1.0, limit / max(dot(light, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0001));
        single_ink = linear_to_srgb(light * dimmed);
    }
    let readable = select(single_ink, clamp(final_rgb, vec3<f32>(floor_srgb), vec3<f32>(ceiling_srgb)),
        floor_srgb > 0.0 && ceiling_srgb < 1.0);
    final_rgb = mix(final_rgb, readable, smoothstep(1.0, 3.0, -d));

    // Blend edge anti-aliasing seamlessly with the exact same dual-layer shadow (zero step at d=0.70).
    var edge_shadow = 0.0;
    if (coverage < 1.0) {
        edge_shadow = shadow_alpha(pos, d);
    }
    let out_a = clamp(coverage + (1.0 - coverage) * edge_shadow, 0.0, 1.0);
    return vec4<f32>(final_rgb * coverage, out_a);
}
