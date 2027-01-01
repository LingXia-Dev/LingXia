//! Unit and GPU pixel tests for `Layer::LiquidGlass` drawn liquid, solid and on the CPU.

use crate::scene::{
    composite::{Layer, Plan, Step},
    glass::{GlassShape, GlassTier, MAX_GLASS_SHAPES, ResolvedGlassMaterial},
};

#[test]
fn plan_validates_liquid_glass_invariants() {
    let valid_shape = GlassShape::new([16.0, 16.0, 64.0, 64.0], 12.0);
    let mat = ResolvedGlassMaterial::shipped("regular", false);

    // Empty shapes rejected.
    assert!(
        Plan::new(
            96,
            96,
            1,
            vec![
                Step::Draw(0..1),
                Step::Push(Layer::LiquidGlass {
                    shapes: vec![],
                    merge_k: 12.0,
                    material: mat,
                    opacity: 1.0,
                    paint: 0,
                }),
                Step::Pop,
            ],
        )
        .is_err()
    );

    // > MAX_GLASS_SHAPES rejected.
    assert!(
        Plan::new(
            96,
            96,
            1,
            vec![
                Step::Draw(0..1),
                Step::Push(Layer::LiquidGlass {
                    shapes: vec![valid_shape; MAX_GLASS_SHAPES + 1],
                    merge_k: 12.0,
                    material: mat,
                    opacity: 1.0,
                    paint: 0,
                }),
                Step::Pop,
            ],
        )
        .is_err()
    );

    // Valid single-shape plan passes.
    assert!(
        Plan::new(
            96,
            96,
            1,
            vec![
                Step::Draw(0..1),
                Step::Push(Layer::LiquidGlass {
                    shapes: vec![valid_shape],
                    merge_k: 0.0,
                    material: mat,
                    opacity: 1.0,
                    paint: 0,
                }),
                Step::Pop,
            ],
        )
        .is_ok()
    );
}

#[test]
fn large_displays_flatten_glass_to_the_theme_fill_in_both_appearances() {
    use crate::renderer::raster::{Buffers, backend::RasterBackend};
    let module = crate::session::tests::source("function render(){return h('view',{})}");
    let list = crate::ViewSession::new(&module)
        .unwrap()
        .layout(96, 96, 1.0)
        .unwrap();
    for dark in [false, true] {
        let material = ResolvedGlassMaterial::shipped("regular", dark);
        let plan = Plan::new(
            96,
            96,
            0,
            vec![
                Step::Push(Layer::LiquidGlass {
                    shapes: vec![GlassShape::new([16.0, 16.0, 64.0, 64.0], 8.0)],
                    merge_k: 0.0,
                    material,
                    opacity: 0.5,
                    paint: 0,
                }),
                Step::Pop,
            ],
        )
        .unwrap();
        let (flat, lost) = plan.within(96 * 96 * 4);
        assert_eq!(lost, 1);
        assert!(matches!(
            flat.steps(),
            [Step::Push(Layer::LiquidGlass { material, .. }), Step::Pop]
                if material.mode == GlassTier::Solid
        ));
        let mut buffers = Buffers::default();
        let mut workers = Vec::new();
        let mut raster = RasterBackend::new(
            &list,
            &mut buffers,
            &mut workers,
            None,
            Default::default(),
            None,
            None,
        );
        let pixels = flat.render(&mut raster).unwrap();
        let at = (48 * 96 + 48) * 4;
        let fill = material.fallback_fill.map(|c| (c * 255.0).round() as u8);
        assert_eq!(&pixels.data_as_u8_slice()[at..at + 4], &fill);
        assert_eq!(fill[3], 255);
        assert_eq!(fill[0] < 128, dark);
    }
}

#[test]
fn cpu_raster_renders_liquid_glass_as_solid_tier_zero() {
    use crate::renderer::raster::{Buffers, backend::RasterBackend};

    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:96,height:96,backgroundColor:'#dc1e1e'}})}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(96, 96, 1.0).unwrap();
    let draw_count = list.commands.len() + 1;

    let mut mat = ResolvedGlassMaterial::shipped("regular", false);
    mat.fallback_fill = [0.2, 0.8, 0.3, 1.0]; // distinct solid green
    mat.fallback_border = [0.1, 0.1, 0.9, 1.0];

    let plan = Plan::new(
        96,
        96,
        draw_count,
        vec![
            Step::Draw(0..draw_count),
            Step::Push(Layer::LiquidGlass {
                shapes: vec![GlassShape::new([24.0, 24.0, 48.0, 48.0], 8.0)],
                merge_k: 0.0,
                material: mat,
                opacity: 1.0,
                paint: list.commands.len(),
            }),
            Step::Pop,
        ],
    )
    .unwrap();

    let mut buffers = Buffers::default();
    let mut workers = Vec::new();
    let mut backend = RasterBackend::new(
        &list,
        &mut buffers,
        &mut workers,
        None,
        Default::default(),
        None,
        None,
    );
    let pixmap = plan.render(&mut backend).unwrap();
    let px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * 96 + x) * 4;
        let data = pixmap.data_as_u8_slice();
        [data[i], data[i + 1], data[i + 2], data[i + 3]]
    };

    // Outside glass box: untouched red background.
    assert_eq!(px(8, 8), [220, 30, 30, 255]);
    assert!(px(48, 75)[0] < 220);
    // Center of glass box: solid green fallback_fill (~[51, 204, 77, 255]).
    let center = px(48, 48);
    assert!(
        center[1] > 190 && center[0] < 70 && center[3] == 255,
        "{center:?}"
    );
}

#[cfg(feature = "gpu")]
fn readback_surface(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    surface: &crate::renderer::gpu::composite::Surface,
) -> (u16, u16, Vec<u8>) {
    let size = surface.size();
    let (w, h) = (size.width, size.height);
    let bytes_per_row = (u32::from(w) * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("liquid glass readback"),
        size: u64::from(bytes_per_row) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        surface.texture().as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(u32::from(h)),
            },
        },
        wgpu::Extent3d {
            width: u32::from(w),
            height: u32::from(h),
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(std::time::Duration::from_secs(5)),
    });
    rx.recv().unwrap().unwrap();
    let mapped = slice.get_mapped_range().unwrap();
    let mut pixels = Vec::with_capacity(usize::from(w) * usize::from(h) * 4);
    for row in 0..usize::from(h) {
        let start = row * bytes_per_row as usize;
        pixels.extend_from_slice(&mapped[start..start + usize::from(w) * 4]);
    }
    drop(mapped);
    buffer.unmap();
    (w, h, pixels)
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_liquid_glass_renders_all_three_tiers_on_metal() {
    use kurbo::Rect;
    use peniko::color::{AlphaColor, Srgb};

    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let info = context.devices[id].adapter().get_info();
    eprintln!("LiquidGlass GPU adapter: {info:?}");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;

    let size = 128u16;
    let mut mat = ResolvedGlassMaterial::shipped("regular", false);
    mat.blur_radius = 12.0;
    mat.fallback_fill = [0.2, 0.85, 0.3, 1.0];

    let plan_as = |mode| {
        let mut material = mat;
        material.mode = mode;
        if mode == GlassTier::Solid {
            material.fallback_fill = mat.plain_fill();
        }
        Plan::new(
            size,
            size,
            1,
            vec![
                Step::Draw(0..1),
                Step::Push(Layer::LiquidGlass {
                    shapes: vec![GlassShape::new([24.0, 24.0, 80.0, 80.0], 18.0)],
                    merge_k: 0.0,
                    material,
                    opacity: 1.0,
                    paint: 0,
                }),
                Step::Pop,
            ],
        )
        .unwrap()
    };

    let draw_bg = |range: std::ops::Range<usize>,
                   origin: (u16, u16),
                   scene: &mut vello_gpu::Scene,
                   _bindings: &mut vello_gpu::TextureBindings|
     -> Result<(), String> {
        if range.contains(&0) {
            scene.set_transform(kurbo::Affine::translate((
                -f64::from(origin.0),
                -f64::from(origin.1),
            )));
            scene.set_paint(AlphaColor::<Srgb>::from_rgb8(230, 30, 30));
            scene.fill_rect(&Rect::new(0.0, 0.0, 64.0, 128.0));
            scene.set_paint(AlphaColor::<Srgb>::from_rgb8(30, 70, 235));
            scene.fill_rect(&Rect::new(64.0, 0.0, 128.0, 128.0));
        }
        Ok(())
    };

    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);

    // 1. Liquid
    let out_liquid = compositor
        .render(&plan_as(GlassTier::Liquid), device, queue, draw_bg)
        .unwrap();
    let stats_liquid = compositor.stats();
    assert_eq!(stats_liquid.glass_groups, 1);
    assert_eq!(
        stats_liquid.submits, stats_liquid.clears,
        "glass should ride the placement submit"
    );
    assert_eq!(stats_liquid.glass_mode_counts, [0, 1]);
    assert!(stats_liquid.capture_pixels > 0);
    let (_, _, px_liquid) = readback_surface(device, queue, &out_liquid);
    let at = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
        let i = (y * usize::from(size) + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    };
    // Outside glass: pure red on left, pure blue on right.
    assert_eq!(at(&px_liquid, 8, 8), [230, 30, 30, 255]);
    assert_eq!(at(&px_liquid, 120, 8), [30, 70, 235, 255]);
    // Center seam (x=64, y=64): blended red+blue + white tint -> both R and B elevated!
    let center_liquid = at(&px_liquid, 64, 64);
    assert!(
        center_liquid[0] > 90 && center_liquid[2] > 90 && center_liquid[3] == 255,
        "center_liquid={center_liquid:?}"
    );
    // The top rim (x=64, y=25) catches the light.
    let rim_liquid = at(&px_liquid, 64, 25);
    let rim_luma = u16::from(rim_liquid[0]) + u16::from(rim_liquid[1]) + u16::from(rim_liquid[2]);
    let ctr_luma =
        u16::from(center_liquid[0]) + u16::from(center_liquid[1]) + u16::from(center_liquid[2]);
    assert!(
        rim_luma > ctr_luma,
        "expected Fresnel top rim ({rim_liquid:?}) brighter than center ({center_liquid:?})"
    );

    // 2. Solid
    let out_solid = compositor
        .render(&plan_as(GlassTier::Solid), device, queue, draw_bg)
        .unwrap();
    let stats_solid = compositor.stats();
    assert_eq!(stats_solid.glass_groups, 1);
    assert_eq!(stats_solid.glass_mode_counts, [1, 0]);
    assert_eq!(
        stats_solid.capture_pixels, 0,
        "solid glass reads nothing beneath it"
    );
    let (_, _, px_solid) = readback_surface(device, queue, &out_solid);
    assert_eq!(at(&px_solid, 8, 8), [230, 30, 30, 255]);
    for pixels in [&px_solid, &px_liquid] {
        assert!(at(pixels, 48, 107)[0] < 230, "missing elevation");
    }
    let center_solid = at(&px_solid, 64, 64);
    // The plain fill lets a little of the page through.
    assert!(
        center_solid[1] > 180 && center_solid[0] < 70 && center_solid[3] == 255,
        "center_solid={center_solid:?}"
    );
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_liquid_glass_group_smin_merges_adjacent_shapes() {
    use kurbo::Rect;
    use peniko::color::{AlphaColor, Srgb};

    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;

    let size = 128u16;
    let mut mat = ResolvedGlassMaterial::shipped("regular", false);
    mat.mode = GlassTier::Liquid;
    mat.tint_color = [1.0, 1.0, 1.0, 0.5];

    // Two pills separated by a 6px gap (x=54..60) at y=34..94.
    let plan = Plan::new(
        size,
        size,
        1,
        vec![
            Step::Draw(0..1),
            Step::Push(Layer::LiquidGlass {
                shapes: vec![
                    GlassShape::new([14.0, 34.0, 40.0, 60.0], 14.0),
                    GlassShape::new([60.0, 34.0, 40.0, 60.0], 14.0),
                ],
                merge_k: 16.0,
                material: mat,
                opacity: 1.0,
                paint: 0,
            }),
            Step::Pop,
        ],
    )
    .unwrap();

    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let output = compositor
        .render(&plan, device, queue, |range, origin, scene, _| {
            if range.contains(&0) {
                scene.set_transform(kurbo::Affine::translate((
                    -f64::from(origin.0),
                    -f64::from(origin.1),
                )));
                // Solid dark background so the bright glass bridge stands out clearly.
                scene.set_paint(AlphaColor::<Srgb>::from_rgb8(10, 10, 20));
                scene.fill_rect(&Rect::new(0.0, 0.0, 128.0, 128.0));
            }
            Ok(())
        })
        .unwrap();

    let (_, _, pixels) = readback_surface(device, queue, &output);
    let at = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * usize::from(size) + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    };

    // Far outside: untouched dark background.
    assert_eq!(at(4, 4), [10, 10, 20, 255]);
    // Inside the 6px gap at (57, 64): merged by smin -> noticeably brighter than background!
    let bridge = at(57, 64);
    assert!(
        bridge[0] > 80 && bridge[1] > 80 && bridge[2] > 80,
        "expected smin liquid bridge in gap between pills, got {bridge:?}"
    );
}

#[test]
fn js_view_style_glass_builds_liquid_glass_layer_end_to_end() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:120,height:120,backgroundColor:'#2244aa',padding:20}},h('view',{style:{width:80,height:56,borderRadius:16,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(120, 120, 2.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let has_glass = plan.steps().iter().any(|step| {
        matches!(
            step,
            Step::Push(Layer::LiquidGlass { shapes, material, .. })
                if shapes.len() == 1 && material.blur_radius > 0.0
        )
    });
    assert!(
        has_glass,
        "expected Layer::LiquidGlass; glasses={:?}; cmd_len={}; steps={:?}",
        list.retained.glasses,
        list.commands.len(),
        plan.steps(),
    );
}

#[test]
fn nested_glass_shares_one_surface_and_reads_the_visible_label() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:120,height:64,glass:'clear',backgroundColor:'#00000000'}},h('view',{style:{width:100,height:48,glass:'regular'}},h('text',{style:{color:'#ffffff'}},'Play')))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(120, 64, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let ranges: Vec<_> = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::LiquidGlass { material, .. }) => Some(material.text_range),
            _ => None,
        })
        .collect();
    assert_eq!(ranges.len(), 1);
    // The outer surface is `clear`, which holds white ink to 3:1.
    assert!((0.55..0.6).contains(&ranges[0][1]));
}

#[test]
fn glass_on_glass_is_a_plain_fill_and_a_coloured_one_owns_its_ink() {
    let draw = |glass: &str, color: &str| {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:120,height:64,padding:8,glass:'regular'}}}},h('view',{{style:{{width:60,height:40,borderRadius:12,glass:'{glass}'}}}},h('text',{{style:{{color:'{color}'}}}},'Go')))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(120, 64, 1.0).unwrap();
        let plan = list.composition_plan().unwrap();
        let outer: Vec<_> = plan
            .steps()
            .iter()
            .filter_map(|step| match step {
                Step::Push(Layer::LiquidGlass { material, .. }) => Some(material.text_range),
                _ => None,
            })
            .collect();
        assert_eq!(outer.len(), 1, "{glass}: one surface samples the page");
        let fill = list.commands.iter().find_map(|paint| match paint {
            crate::scene::paint::Paint::Rect {
                color,
                bounds: [8.0, 8.0, 60.0, 40.0],
                radius,
                ..
            } => Some((*color, *radius)),
            _ => None,
        });
        (fill.expect("the inner glass shows"), outer[0])
    };
    let ((wash, radius), dark_ink) = draw("regular", "#000000");
    assert_eq!(radius, 12.0);
    assert!(wash[3] > 0 && wash[3] < 60, "{wash:?}");
    assert!(dark_ink[0] > 0.0);
    let palette = crate::theme::Palette::builtin_for(false, false);
    let ((accent, _), outer) = draw("prominent", "#ffffff");
    assert_eq!(accent, palette.role(lingxia_theme::Role::Accent));
    assert_eq!(outer[1], 1.0, "its white label does not darken the bar");
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_glass_over_a_live_web_view_looks_like_glass_over_the_canvas() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let layout = |under: &str| {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('page',{{}},{under}h('view',{{style:{{position:'absolute',top:20,left:20,width:120,height:60,borderRadius:18,glass:'regular'}}}}))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(160, 120, 1.0).unwrap();
        (page, list)
    };
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let mut centre = |list: &crate::DisplayList, mode| {
        let surface = compositor
            .render_display(&drawn_as(list.clone(), mode), device, queue)
            .unwrap();
        let (width, _, pixels) = readback_surface(device, queue, &surface);
        let at = |x: usize, y: usize| {
            let i = (y * usize::from(width) + x) * 4;
            <[u8; 4]>::try_from(&pixels[i..i + 4]).unwrap()
        };
        (at(80, 50), at(4, 110))
    };
    let bare = layout("").1;
    let (mut page, first) = layout(
        "h('webview',{'aria-label':'Doc',src:'https://example.com',style:{width:160,height:120}}),",
    );
    let web = first.nodes.iter().find_map(|n| n.webview.clone()).unwrap();
    crate::scene::webview::set_ready(web.scope, &web.web_id, true);
    let list = page.layout(160, 120, 1.0).unwrap();
    assert!(list.has_web_hole());
    let (expected, _) = centre(&bare, GlassTier::Liquid);
    let (over, hole) = centre(&list, GlassTier::Liquid);
    assert_eq!(hole, [0; 4], "the web view shows beside the glass");
    assert!(
        over.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 3),
        "{over:?} {expected:?}"
    );
    crate::scene::webview::set_ready(web.scope, &web.web_id, false);
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_glass_keeps_no_blur_of_a_frame_gone_by() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    for shade in ["#102030", "#203040", "#304050"] {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:160,height:120,backgroundColor:'{shade}',padding:24}}}},h('view',{{style:{{width:112,height:72,glass:'regular'}}}}))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(160, 120, 1.0).unwrap();
        compositor.render_display(&list, device, queue).unwrap();
        assert_eq!(compositor.cached_glass(), 1, "{shade}");
    }
}

#[test]
fn opposite_foregrounds_do_not_share_a_contrast_guard() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{flexDirection:'row',glassMerge:4}},...['#ffffff','#000000'].map(color=>h('view',{style:{width:72,height:44,glass:'regular'}},h('text',{style:{color}},'Play'))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(160, 64, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let ranges: Vec<_> = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::LiquidGlass { material, .. }) => Some(material.text_range),
            _ => None,
        })
        .collect();
    assert_eq!(ranges.len(), 2);
    // White ink bounds its glass from above, black ink from below.
    assert!(ranges[0][0] == 0.0 && ranges[0][1] < 0.6);
    assert!(ranges[1][1] == 1.0 && ranges[1][0] > 0.3);
}

#[test]
fn resizing_glass_follows_painted_size_and_keeps_the_next_cache_slot() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:160,height:160}},h('view',{style:{width:100,height:80,glass:'regular'}}),h('view',{style:{width:100,height:40,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(160, 160, 1.0).unwrap();
    for width in [0.0, 40.0, 100.0] {
        let mut visual = crate::animation::Visual::default();
        visual.transition.size = Some([width - 100.0, -20.0]);
        let frame = list.clone().animate_for_test(1, visual);
        let plan = frame.composition_plan().unwrap();
        assert_eq!(
            crate::renderer::backdrop_cache::keys(&plan, &frame, true).len(),
            2
        );
        let bounds = plan
            .steps()
            .iter()
            .find_map(|step| match step {
                Step::Push(Layer::LiquidGlass { shapes, .. }) => Some(shapes[0].bounds),
                _ => None,
            })
            .unwrap();
        assert_eq!(bounds, [0.0, 0.0, width as f32, 60.0]);
        assert_eq!(frame.nodes[1].bounds[2], 100.0);
    }
}

#[test]
fn mirrored_glass_reflects_the_clip_and_keeps_positive_optical_lengths() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:160,height:80,scale:[-1,1]}},h('view',{style:{width:60,height:40,borderTopLeftRadius:12,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(160, 80, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let (shape, material) = plan
        .steps()
        .iter()
        .find_map(|step| match step {
            Step::Push(Layer::LiquidGlass {
                shapes, material, ..
            }) => Some((shapes[0], material)),
            _ => None,
        })
        .unwrap();
    assert_eq!(shape.bounds, [100.0, 0.0, 60.0, 40.0]);
    assert_eq!(shape.radii, [0.0, 12.0, 0.0, 0.0]);
    assert!(material.blur_radius > 0.0 && material.edge_width > 0.0);
}

#[test]
fn raster_glass_does_not_steal_the_next_blur_key() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:120,height:120}},h('view',{style:{width:60,height:40,glass:'regular'}}),h('view',{style:{width:80,height:40,backdropFilter:'blur(12px)'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(120, 120, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let raster = super::backdrop_cache::keys(&plan, &list, false);
    let gpu = super::backdrop_cache::keys(&plan, &list, true);
    assert_eq!(raster.len(), 1);
    assert_eq!(gpu.len(), 2);
    assert!(raster[0] == gpu[1]);
    assert!(raster[0] != gpu[0]);
}

#[test]
fn theme_glass_resolution_follows_light_dark_and_high_contrast() {
    use crate::scene::glass::resolve_from_theme;
    let light_pal = crate::theme::Palette::builtin_for(false, false);
    let dark_pal = crate::theme::Palette::builtin_for(true, false);

    let reg_light = resolve_from_theme("regular", false, false, &light_pal).unwrap();
    let reg_dark = resolve_from_theme("regular", true, false, &dark_pal).unwrap();
    let reg_hc = resolve_from_theme("regular", false, true, &light_pal).unwrap();

    assert_eq!(reg_light.mode, GlassTier::Liquid);
    assert_eq!(reg_dark.mode, GlassTier::Liquid);
    assert_eq!(reg_hc.mode, GlassTier::Solid);
    // Light glass lays white over the page, dark glass a mid grey.
    assert!(reg_light.tint_color[0] > 0.9);
    assert!(reg_dark.tint_color[0] < 0.35);
}

#[test]
fn glass_groups_preserve_every_material_when_batching_is_lossy() {
    for (count, last) in [(9, "regular"), (2, "clear")] {
        let children = (1..=count)
            .map(|i| {
                let variant = if i == count { last } else { "regular" };
                format!("h('view',{{style:{{width:20,height:20,glass:'{variant}'}}}})")
            })
            .collect::<Vec<_>>()
            .join(",");
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{flexDirection:'row',glassMerge:4}}}},{children})}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(240, 80, 1.0).unwrap();
        let plan = list.composition_plan().unwrap();
        let materials: Vec<_> = plan
            .steps()
            .iter()
            .filter_map(|step| match step {
                Step::Push(Layer::LiquidGlass { material, .. }) => Some(material),
                _ => None,
            })
            .collect();
        assert_eq!(materials.len(), count);
        if last == "clear" {
            assert_ne!(materials[0], materials[1]);
        }
    }
}

#[test]
fn js_glass_group_batches_children_into_single_smin_layer() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:160,height:100,backgroundColor:'#1a3366',padding:12}},h('view',{style:{flexDirection:'row',gap:6,glassMerge:16}},h('view',{style:{width:48,height:48,borderRadius:16,glass:'regular'}}),h('view',{style:{width:48,height:48,borderRadius:16,glass:'regular'}})))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(480, 300, 3.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let glass_layers: Vec<_> = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::LiquidGlass {
                shapes, merge_k, ..
            }) => Some((shapes.len(), *merge_k)),
            _ => None,
        })
        .collect();
    assert_eq!(
        glass_layers,
        vec![(2, 96.0)],
        "expected one batched Layer::LiquidGlass with 2 shapes and 3x-scaled merge_k=96"
    );
}

/// A thumb swells only into a lens: where the page shows no glass, or on other glass, which nothing
/// samples again, it stays the size of its knob.
#[test]
fn a_thumb_swells_only_where_it_is_a_lens() {
    use crate::scene::paint::Paint;
    let thumb = |around: &str, shows_glass: bool| {
        let module = crate::session::tests::source(&format!(
            "function render(){{const v=useLocal(50);return h('page',{{}},h('view',{{style:{{width:200,height:60{around}}}}},h('slider',{{bind:v,'aria-label':'Seek',className:'lens',style:{{width:160}}}})))}}"
        ))
        .replace(
            "__lingxiaPublish(render);",
            "configureClasses([{name:'lens',when:{part:'thumb'},style:{width:20,height:20,scale:[1.6,1.6],glass:'clear'}}]);__lingxiaPublish(render);",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        page.set_shows_glass(shows_glass);
        let list = page.layout(240, 120, 1.0).unwrap();
        list.commands.iter().find_map(|paint| match paint {
            Paint::Backdrop {
                clip,
                glass: Some(m),
                ..
            } if m.lens => Some((clip.bounds[2], m.mode)),
            Paint::Rect { bounds, .. } if bounds[2] == bounds[3] => {
                Some((bounds[2], GlassTier::Solid))
            }
            _ => None,
        })
    };
    assert_eq!(thumb("", true), Some((32.0, GlassTier::Liquid)));
    assert_eq!(thumb("", false), Some((20.0, GlassTier::Solid)));
    assert_eq!(
        thumb(",glass:'regular'", true),
        Some((20.0, GlassTier::Solid))
    );
}

#[test]
fn a_group_with_a_turned_child_shares_no_surface() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{flexDirection:'row',glassMerge:4}},...[0,20].map(rotate=>h('view',{style:{width:40,height:40,rotate,glass:'regular'}})))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(240, 120, 1.0).unwrap();
    let grouped = list.commands.iter().any(|paint| {
        matches!(
            paint,
            crate::scene::paint::Paint::Backdrop {
                glass_shapes: Some(_),
                ..
            }
        )
    });
    assert!(!grouped, "one surface holds no turned shape");
}

#[test]
fn glass_groups_batch_only_shapes_one_surface_can_show() {
    for (opacity, expected) in [("1", vec![2]), ("0.5", vec![1, 1]), ("0", vec![1])] {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('page',{{}},h('view',{{style:{{width:160,height:60,glassMerge:4}}}},h('view',{{style:{{width:20,height:20,glass:'regular'}}}}),h('view',{{style:{{width:20,height:20,glass:'regular',opacity:{opacity}}}}})))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(240, 120, 1.0).unwrap();
        let plan = list.composition_plan().unwrap();
        let shapes: Vec<_> = plan
            .steps()
            .iter()
            .filter_map(|step| match step {
                Step::Push(Layer::LiquidGlass { shapes, .. }) => Some(shapes.len()),
                _ => None,
            })
            .collect();
        assert_eq!(shapes, expected, "a child at opacity {opacity}");
    }
}

#[test]
fn a_tint_colors_the_glass_of_its_own_element_and_makes_none() {
    let module = crate::session::tests::source(
        "function render(){return h('page',{},h('view',{style:{width:60,height:40,glass:'regular',glassTint:'#ff000080'}}),h('view',{style:{width:60,height:40,glassTint:'accent'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(160, 120, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let tints: Vec<_> = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::LiquidGlass { material, .. }) => Some(material.tint_color),
            _ => None,
        })
        .collect();
    assert_eq!(tints.len(), 1);
    assert_eq!(tints[0][..3], [1.0, 0.0, 0.0]);
    assert!((tints[0][3] - 0.52 * 128.0 / 255.0).abs() < 1e-5);
}

#[test]
fn modal_scrim_keeps_the_resting_material_but_blocks_pointer_light() {
    let module = crate::session::tests::source(
        "function render(){return h('page',{},h('view',{style:{width:60,height:40,glass:'regular'}}),h('dialog',{open:true,'aria-label':'Sheet',onOpenChange(){},style:{width:100,height:80,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(200, 160, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let layers: Vec<_> = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::LiquidGlass { material, .. }) => {
                Some((material.mode, material.interactive))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        layers,
        [(GlassTier::Liquid, false), (GlassTier::Liquid, true)]
    );
}

#[test]
fn only_overlapping_captures_depend_on_the_light_below() {
    let module = crate::session::tests::source(
        "function render(){return h('page',{},...[0,32,600].map(left=>h('view',{key:String(left),style:{position:'absolute',left,top:0,width:64,height:48,glass:'regular'}})))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = page.layout(800, 200, 1.0).unwrap();
    let plan = list.composition_plan().unwrap();
    let keys = |light| {
        let mut list = list.clone();
        list.set_glass_light_pos(light);
        super::backdrop_cache::keys(&plan, &list, true)
    };
    let dark = keys(None);
    let lit = keys(Some([16.0, 16.0]));
    assert_eq!(lit.len(), 3);
    assert!(dark[0] == lit[0]);
    assert!(dark[1] != lit[1]);
    assert!(dark[2] == lit[2]);
}

#[test]
fn pointer_damage_stays_near_the_lit_glass() {
    let module = crate::session::tests::source(
        "function render(){return h('page',{},h('view',{style:{width:64,height:48,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let rest = page.layout(800, 600, 1.0).unwrap();
    let mut hover = rest.clone();
    hover.set_glass_light_pos(Some([700.0, 500.0]));
    assert!(hover.damage_since(&rest, false).unwrap().is_empty());
    hover.set_glass_light_pos(Some([32.0, 24.0]));
    let boxes = hover.damage_since(&rest, false).unwrap();
    assert_eq!(boxes.len(), 1);
    assert!(boxes[0][2] < 200 && boxes[0][3] < 200);
    assert_eq!(rest.damage_since(&hover, false).unwrap(), boxes);
}

#[cfg(feature = "gpu")]
fn drawn_as(mut list: crate::DisplayList, mode: GlassTier) -> crate::DisplayList {
    for paint in &mut list.commands {
        if let crate::scene::paint::Paint::Backdrop {
            glass: Some(material),
            ..
        } = paint
        {
            material.mode = mode;
        }
    }
    list
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_glass_reuses_only_unchanged_backdrops() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;

    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:160,height:120,backgroundColor:'#1d3b8b',padding:24}},h('view',{style:{width:112,height:72,borderRadius:18,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let list = drawn_as(page.layout(160, 120, 1.0).unwrap(), GlassTier::Liquid);

    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let first = compositor.render_display(&list, device, queue).unwrap();
    let cold = compositor.stats();
    assert_eq!(cold.glass_cache_hits, 0);
    let second = compositor.render_display(&list, device, queue).unwrap();
    let warm = compositor.stats();
    assert_eq!(warm.glass_cache_hits, 1);
    let pixels = |surface| readback_surface(device, queue, surface).2;
    assert_eq!(pixels(&first), pixels(&second));
    let mut changed = crate::ViewSession::new(&module.replace("#1d3b8b", "#dc5533")).unwrap();
    let changed = drawn_as(changed.layout(160, 120, 1.0).unwrap(), GlassTier::Liquid);
    let third = compositor.render_display(&changed, device, queue).unwrap();
    assert_eq!(compositor.stats().glass_cache_hits, 0);
    assert_ne!(pixels(&second), pixels(&third));
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_overlay_glass_shows_the_page_beneath_and_is_solid_without_one() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let layout = |source: &str| {
        crate::ViewSession::new(&crate::session::tests::source(source))
            .unwrap()
            .layout(160, 120, 1.0)
            .unwrap()
    };
    let page = |color: &str| {
        layout(&format!(
            "function render(){{return h('view',{{style:{{width:160,height:120,backgroundColor:'{color}'}}}})}}"
        ))
    };
    let mut overlay = layout(
        "function render(){return h('view',{style:{width:160,height:120,backgroundColor:'#00000066',padding:24}},h('view',{style:{width:112,height:72,borderRadius:18,glass:'regular'}}))}",
    );
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let mut draw = |list: &crate::DisplayList| {
        let surface = compositor.render_display(list, device, queue).unwrap();
        let (width, _, pixels) = readback_surface(device, queue, &surface);
        let at = |x: usize, y: usize| {
            let i = (y * usize::from(width) + x) * 4;
            <[u8; 4]>::try_from(&pixels[i..i + 4]).unwrap()
        };
        (surface.clone(), at(80, 60), at(4, 4))
    };
    let mut over = |color: &str, revision: u64| {
        let (surface, ..) = draw(&page(color));
        let mut list = overlay.clone();
        list.underlay = Some(crate::renderer::gpu::underlay::Underlay::new(
            surface.view().clone(),
            Some(surface.clone()),
            1,
            revision,
        ));
        list.set_see_through();
        let (_, glass, corner) = draw(&list);
        (glass, corner)
    };
    let (white, corner) = over("#ffffff", 1);
    let (red, _) = over("#ff0000", 2);
    assert!(
        white[0] > 190 && white[3] == 255,
        "bright over a dimmed white page: {white:?}"
    );
    assert!(red[0] > red[1] + 30, "the page's colour shows: {red:?}");
    assert!(
        corner[0] < 10 && corner[3] < 150,
        "the page is not drawn beside the glass: {corner:?}"
    );
    // Nothing to look at: solid, not the scrim's black.
    overlay.set_see_through();
    let (_, solid, _) = draw(&overlay);
    assert!(solid[0] > 190 && solid[3] == 255, "{solid:?}");
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_glass_splits_the_page_only_over_what_was_drawn_beneath_it() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let page = |cards: &str| {
        let module = crate::session::tests::source(&format!(
            "function card(top){{return h('view',{{style:{{position:'absolute',left:20,top,width:160,height:60,borderRadius:16,glass:'regular'}}}},h('view',{{style:{{margin:12,height:20,backgroundColor:'#c02020'}}}}))}}function render(){{return h('view',{{style:{{width:200,height:320,backgroundColor:'#1d3b8b'}}}},{cards})}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        page.layout(200, 320, 1.0).unwrap()
    };
    // Liquid surfaces carry their shadow at full resolution: four outgrow the frame's worth of
    // surfaces a recording may hold, which costs one more pass.
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let mut draw = |cards: &str| {
        let output = compositor
            .render_display(&page(cards), device, queue)
            .unwrap();
        let stats = compositor.stats();
        compositor.clear();
        (stats.draws, readback_surface(device, queue, &output).2)
    };
    // The page beneath, then every card at once.
    let (draws, column) = draw("card(16),card(92),card(168),card(244)");
    assert_eq!(draws, 3);
    // A card over another reads it, so it waits for it.
    assert_eq!(draw("card(16),card(50)").0, 3);
    // The shared pass shows a card as it shows alone.
    let (_, alone) = draw("card(244)");
    let at = |pixels: &[u8], x: usize, y: usize| {
        let i = (y * 200 + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    for (x, y) in [(100, 295), (40, 290), (100, 265)] {
        let (a, b) = (at(&column, x, y), at(&alone, x, y));
        assert!(
            a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3),
            "at {x},{y}: {a:?} {b:?}"
        );
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_opaque_prominent_glass_captures_nothing_and_ignores_the_page() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let mut draw = |page: &str| {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:160,height:120,backgroundColor:'{page}',padding:24}}}},h('view',{{style:{{width:112,height:72,borderRadius:18,glass:'prominent'}}}}))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(160, 120, 1.0).unwrap();
        let output = compositor.render_display(&list, device, queue).unwrap();
        let stats = compositor.stats();
        assert_eq!(
            (stats.glass_groups, stats.copies, stats.capture_pixels),
            (1, 0, 0)
        );
        readback_surface(device, queue, &output).2
    };
    let (dark, light) = (draw("#101010"), draw("#f0f0f0"));
    for y in 28..92 {
        for x in 44..116 {
            let i = (y * 160 + x) * 4;
            assert_eq!(dark[i..i + 3], light[i..i + 3], "at {x},{y}");
        }
    }
    let i = (60 * 160 + 80) * 4;
    let [r, g, b, _] = crate::theme::Palette::builtin(false).role(lingxia_theme::Role::Accent);
    assert!(
        dark[i..i + 3]
            .iter()
            .zip([r, g, b])
            .all(|(a, b)| a.abs_diff(b) <= 2),
        "the accent as it is: {:?}",
        &dark[i..i + 3]
    );
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_liquid_glass_reuses_blur_cache_on_pointer_light_move() {
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;

    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{width:160,height:120,backgroundColor:'#1d3b8b',padding:24}},h('view',{style:{width:112,height:72,borderRadius:18,glass:'regular'}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let mut list = page.layout(160, 120, 1.0).unwrap();

    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);

    // Frame 1: pointer at top-left -> misses cache, captures + Kawase blurs.
    list.set_glass_light_pos(Some([24.0, 24.0]));
    let f1 = compositor.render_display(&list, device, queue).unwrap();
    let s1 = compositor.stats();
    assert_eq!(s1.glass_groups, 1);
    assert_eq!(s1.glass_cache_hits, 0);
    assert!(s1.capture_pixels > 0);
    let (_, _, px1) = readback_surface(device, queue, &f1);

    // Frame 2: pointer moves to bottom-right -> 100% cache hit, 0 copies, 0 capture!
    list.set_glass_light_pos(Some([136.0, 96.0]));
    let f2 = compositor.render_display(&list, device, queue).unwrap();
    let s2 = compositor.stats();
    assert_eq!(s2.glass_groups, 1);
    assert_eq!(
        s2.glass_cache_hits, 1,
        "expected GlassBlurCache hit on pointer move"
    );
    assert_eq!(
        s2.capture_pixels, 0,
        "expected zero backdrop capture on cache hit"
    );
    assert_eq!(s2.copies, 0, "expected zero texture copies on cache hit");
    assert!(
        s2.draws < s1.draws,
        "a cache hit should avoid the source draw boundary"
    );
    let (_, _, px2) = readback_surface(device, queue, &f2);

    // Verify the specular highlight visibly moved!
    assert_ne!(px1, px2, "a moving pointer relights the rim");
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_draws_every_group_of_a_full_page() {
    use kurbo::{Circle, Rect};
    use peniko::color::{AlphaColor, Srgb};

    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;

    let (w, h) = (800u16, 520u16);
    let mut regular_light = ResolvedGlassMaterial::shipped("regular", false);
    regular_light.blur_radius = 18.0;
    regular_light.edge_width = 22.0;

    let mut clear_light = ResolvedGlassMaterial::shipped("clear", false);
    clear_light.blur_radius = 10.0;
    clear_light.edge_width = 20.0;

    let mut prominent_light = ResolvedGlassMaterial::shipped("prominent", false);
    prominent_light.blur_radius = 22.0;
    prominent_light.edge_width = 24.0;

    let mut regular_dark = ResolvedGlassMaterial::shipped("regular", true);
    regular_dark.blur_radius = 18.0;
    regular_dark.edge_width = 22.0;

    let plan = Plan::new(
        w,
        h,
        1,
        vec![
            Step::Draw(0..1),
            // Card 1: Regular Light
            Step::Push(Layer::LiquidGlass {
                shapes: vec![GlassShape::new([48.0, 48.0, 210.0, 170.0], 34.0)],
                merge_k: 0.0,
                material: regular_light,
                opacity: 1.0,
                paint: 0,
            }),
            Step::Pop,
            // Card 2: Clear Media Overlay
            Step::Push(Layer::LiquidGlass {
                shapes: vec![GlassShape::new([295.0, 48.0, 210.0, 170.0], 34.0)],
                merge_k: 0.0,
                material: clear_light,
                opacity: 1.0,
                paint: 0,
            }),
            Step::Pop,
            // Card 3: Prominent Light
            Step::Push(Layer::LiquidGlass {
                shapes: vec![GlassShape::new([542.0, 48.0, 210.0, 170.0], 34.0)],
                merge_k: 0.0,
                material: prominent_light,
                opacity: 1.0,
                paint: 0,
            }),
            Step::Pop,
            // Card 4: Regular Dark (bottom-left)
            Step::Push(Layer::LiquidGlass {
                shapes: vec![GlassShape::new([48.0, 260.0, 310.0, 190.0], 36.0)],
                merge_k: 0.0,
                material: regular_dark,
                opacity: 1.0,
                paint: 0,
            }),
            Step::Pop,
            // Group 5: Floating Apple Dock with 3 smin-fused pills (bottom-right)
            Step::Push(Layer::LiquidGlass {
                shapes: vec![
                    GlassShape::new([416.0, 310.0, 108.0, 96.0], 42.0),
                    GlassShape::new([532.0, 310.0, 108.0, 96.0], 42.0),
                    GlassShape::new([648.0, 310.0, 96.0, 96.0], 48.0),
                ],
                merge_k: 34.0,
                material: regular_light,
                opacity: 1.0,
                paint: 0,
            }),
            Step::Pop,
        ],
    )
    .unwrap();

    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    compositor
        .render(&plan, device, queue, |range, origin, scene, _| {
            if range.contains(&0) {
                scene.set_transform(kurbo::Affine::translate((
                    -f64::from(origin.0),
                    -f64::from(origin.1),
                )));
                // Rich colorful wallpaper backdrop with sharp geometric edges so
                // lens refraction, chromatic dispersion, and Dual Kawase blur pop.
                scene.set_paint(AlphaColor::<Srgb>::from_rgb8(14, 24, 56));
                scene.fill_rect(&Rect::new(0.0, 0.0, 800.0, 520.0));
                // Colorful diagonal bands / stripes
                let stripes = [
                    (0.0, 130.0, (255, 76, 98)),
                    (130.0, 260.0, (255, 168, 38)),
                    (260.0, 400.0, (36, 198, 220)),
                    (400.0, 540.0, (112, 86, 255)),
                    (540.0, 680.0, (255, 84, 178)),
                    (680.0, 800.0, (46, 224, 152)),
                ];
                for (x0, x1, (r, g, b)) in stripes {
                    scene.set_paint(AlphaColor::<Srgb>::from_rgb8(r, g, b));
                    scene.fill_rect(&Rect::new(x0, 0.0, x1, 260.0));
                }
                // Crisp high-contrast dark & light checkerboard stripes across bottom half
                for i in 0..16 {
                    let x = f64::from(i) * 50.0;
                    let c = if i % 2 == 0 {
                        AlphaColor::<Srgb>::from_rgb8(24, 32, 62)
                    } else {
                        AlphaColor::<Srgb>::from_rgb8(236, 244, 255)
                    };
                    scene.set_paint(c);
                    scene.fill_rect(&Rect::new(x, 260.0, x + 50.0, 520.0));
                }
                // Luminous orbs crossing glass rims to highlight meniscus refraction
                scene.set_paint(AlphaColor::<Srgb>::from_rgb8(255, 232, 92));
                scene.fill_path(&kurbo::Shape::to_path(
                    &Circle::new((160.0, 140.0), 75.0),
                    0.1,
                ));
                scene.set_paint(AlphaColor::<Srgb>::from_rgb8(255, 64, 140));
                scene.fill_path(&kurbo::Shape::to_path(
                    &Circle::new((410.0, 150.0), 80.0),
                    0.1,
                ));
                scene.set_paint(AlphaColor::<Srgb>::from_rgb8(64, 245, 190));
                scene.fill_path(&kurbo::Shape::to_path(
                    &Circle::new((640.0, 140.0), 75.0),
                    0.1,
                ));
                scene.set_paint(AlphaColor::<Srgb>::from_rgb8(255, 118, 52));
                scene.fill_path(&kurbo::Shape::to_path(
                    &Circle::new((575.0, 358.0), 85.0),
                    0.1,
                ));
            }
            Ok(())
        })
        .unwrap();

    let stats = compositor.stats();
    assert_eq!(stats.glass_groups, 5);
    assert_eq!(stats.glass_mode_counts, [0, 5]);
}

/// What a label on `regular` glass stands on, over any page: the shader holds the guard's bound.
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_labels_on_regular_glass_read_over_any_page() {
    use lingxia_theme::{Rgba, Role, contrast};
    use peniko::color::{AlphaColor, Srgb};

    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let (width, height) = (256u16, 128u16);
    for dark in [false, true] {
        let palette = crate::theme::Palette::builtin(dark);
        let material =
            crate::scene::glass::resolve_from_theme("regular", dark, false, &palette).unwrap();
        let text = Rgba(palette.role(Role::Text));
        for [r, g, b] in [
            [255, 255, 255],
            [0, 0, 0],
            [128, 128, 128],
            [255, 76, 98],
            [36, 198, 220],
            [112, 86, 255],
            [255, 232, 92],
            [64, 245, 190],
        ] {
            let plan = Plan::new(
                width,
                height,
                1,
                vec![
                    Step::Draw(0..1),
                    Step::Push(Layer::LiquidGlass {
                        shapes: vec![GlassShape::new([16.0, 40.0, 224.0, 56.0], 28.0)],
                        merge_k: 0.0,
                        material,
                        opacity: 1.0,
                        paint: 0,
                    }),
                    Step::Pop,
                ],
            )
            .unwrap();
            let page = |range: std::ops::Range<usize>,
                        origin: (u16, u16),
                        scene: &mut vello_gpu::Scene,
                        _: &mut vello_gpu::TextureBindings|
             -> Result<(), String> {
                if range.contains(&0) {
                    scene.set_transform(kurbo::Affine::translate((
                        -f64::from(origin.0),
                        -f64::from(origin.1),
                    )));
                    scene.set_paint(AlphaColor::<Srgb>::from_rgb8(r, g, b));
                    let page = [0.0, 0.0, f64::from(width), f64::from(height)];
                    scene.fill_rect(&kurbo::Rect::new(page[0], page[1], page[2], page[3]));
                }
                Ok(())
            };
            let out = compositor.render(&plan, device, queue, page).unwrap();
            let (_, _, pixels) = readback_surface(device, queue, &out);
            for x in [48usize, 128, 208] {
                let i = (68 * usize::from(width) + x) * 4;
                let ground = Rgba([pixels[i], pixels[i + 1], pixels[i + 2], 255]);
                let ratio = contrast(text, ground);
                assert!(
                    ratio >= 4.45,
                    "dark {dark}: {ratio:.2}:1 on {:?} over {:?}",
                    ground.0,
                    [r, g, b]
                );
            }
        }
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn gpu_tab_bar_pill_items_read_over_any_page_at_liquid() {
    use kurbo::Rect;
    use lingxia_theme::{Rgba, Role, contrast};
    use peniko::color::{AlphaColor, Srgb};

    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let (width, height) = (256u16, 128u16);
    let pages: [[u8; 3]; 7] = [
        [255, 255, 255],
        [0, 0, 0],
        [128, 128, 128],
        [255, 0, 0],
        [0, 200, 0],
        [0, 0, 255],
        [255, 220, 0],
    ];
    for dark in [false, true] {
        let palette = crate::theme::Palette::builtin(dark);
        let mut material = crate::scene::chrome_material::bar_glass(dark, false, &palette).unwrap();
        material.chrome_lens = Some([4., 4., 56., 48., 1.]);
        assert_eq!(material.mode, GlassTier::Liquid);
        assert!(!material.interactive);
        let [tr, tg, tb, _] = palette.role(Role::Text);
        let text = Rgba([tr, tg, tb, 255]);
        for [r, g, b] in pages {
            let plan_for = |material| {
                Plan::new(
                    width,
                    height,
                    1,
                    vec![
                        Step::Draw(0..1),
                        Step::Push(Layer::LiquidGlass {
                            shapes: vec![GlassShape::new([16.0, 40.0, 224.0, 56.0], 28.0)],
                            merge_k: 0.0,
                            material,
                            opacity: 1.0,
                            paint: 0,
                        }),
                        Step::Pop,
                    ],
                )
                .unwrap()
            };
            let plan = plan_for(material);
            let page = |range: std::ops::Range<usize>,
                        origin: (u16, u16),
                        scene: &mut vello_gpu::Scene,
                        _: &mut vello_gpu::TextureBindings|
             -> Result<(), String> {
                if range.contains(&0) {
                    scene.set_transform(kurbo::Affine::translate((
                        -f64::from(origin.0),
                        -f64::from(origin.1),
                    )));
                    scene.set_paint(AlphaColor::<Srgb>::from_rgb8(r, g, b));
                    scene.fill_rect(&Rect::new(0.0, 0.0, f64::from(width), f64::from(height)));
                }
                Ok(())
            };
            let out = compositor.render(&plan, device, queue, page).unwrap();
            let (_, _, pixels) = readback_surface(device, queue, &out);
            if [r, g, b] == [128; 3] {
                let mut moved = material;
                moved.chrome_lens = Some([164., 4., 56., 48., 1.]);
                let out = compositor
                    .render(&plan_for(moved), device, queue, page)
                    .unwrap();
                let (_, _, after) = readback_surface(device, queue, &out);
                let mut changed = [false; 2];
                for (i, (before, now)) in pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(after.as_chunks::<4>().0.iter())
                    .enumerate()
                {
                    if before == now {
                        continue;
                    }
                    let x = i % usize::from(width);
                    let y = i / usize::from(width);
                    assert!((44..92).contains(&y));
                    match x {
                        20..76 => changed[0] = true,
                        180..236 => changed[1] = true,
                        _ => panic!("selection changed the plate outside both cells at ({x}, {y})"),
                    }
                }
                assert_eq!(
                    changed,
                    [true, true],
                    "the old lens clears and the new one lights"
                );
            }
            // Where the items sit: across the pill's interior, clear of the rim.
            for x in [22usize, 25, 48, 71, 74, 128, 208] {
                let i = (68 * usize::from(width) + x) * 4;
                let ground = Rgba([pixels[i], pixels[i + 1], pixels[i + 2], 255]);
                let ratio = contrast(text, ground);
                assert!(
                    ratio >= 4.45,
                    "dark {dark}: text at {ratio:.2}:1 on {:?} over {:?}",
                    ground.0,
                    [r, g, b]
                );
            }
            // The shades the system's bar takes over these pages on iOS 27. Dark glass over white is
            // held darker than its 185, for the ink.
            let want = match ([r, g, b], dark) {
                ([0, 0, 0], false) => 132,
                ([255, 255, 255], false) => 253,
                ([0, 0, 0], true) => 32,
                _ => continue,
            };
            let got = pixels[(68 * usize::from(width) + 128) * 4];
            assert!(got.abs_diff(want) <= 4, "dark {dark}: {got}, not {want}");
        }
    }
}

/// With `LINGXIA_GLASS_REFERENCE` naming a directory, records content glass pixels there when
/// absent and otherwise requires the same bytes: run it before and after a shader change.
#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter and LINGXIA_GLASS_REFERENCE; run with --features gpu -- --ignored"]
fn gpu_content_glass_matches_its_recorded_pixels() {
    use kurbo::Rect;
    use peniko::color::{AlphaColor, Srgb};

    let Some(dir) = std::env::var_os("LINGXIA_GLASS_REFERENCE").map(std::path::PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let (width, height) = (256u16, 160u16);
    let materials = [
        (
            "regular-light",
            ResolvedGlassMaterial::shipped("regular", false),
        ),
        (
            "regular-dark",
            ResolvedGlassMaterial::shipped("regular", true),
        ),
        (
            "clear-light",
            ResolvedGlassMaterial::shipped("clear", false),
        ),
        (
            "prominent-light",
            ResolvedGlassMaterial::shipped("prominent", false),
        ),
    ];
    let shapes = [
        (
            "pill",
            vec![GlassShape::new([16.0, 40.0, 224.0, 56.0], 28.0)],
        ),
        (
            "merged",
            vec![
                GlassShape::new([20.0, 30.0, 100.0, 80.0], 24.0),
                GlassShape::new([110.0, 50.0, 120.0, 70.0], 20.0),
            ],
        ),
    ];
    for (name, mut material) in materials {
        material.pixel_scale = 2.0;
        for (shape_name, shapes) in &shapes {
            let plan = Plan::new(
                width,
                height,
                1,
                vec![
                    Step::Draw(0..1),
                    Step::Push(Layer::LiquidGlass {
                        shapes: shapes.clone(),
                        merge_k: 16.0,
                        material,
                        opacity: 1.0,
                        paint: 0,
                    }),
                    Step::Pop,
                ],
            )
            .unwrap();
            // Stripes and a ramp, so refraction, blur and the guard all show in the bytes.
            let page = |range: std::ops::Range<usize>,
                        origin: (u16, u16),
                        scene: &mut vello_gpu::Scene,
                        _: &mut vello_gpu::TextureBindings|
             -> Result<(), String> {
                if range.contains(&0) {
                    scene.set_transform(kurbo::Affine::translate((
                        -f64::from(origin.0),
                        -f64::from(origin.1),
                    )));
                    for x in 0..16u8 {
                        let v = x * 17;
                        scene.set_paint(AlphaColor::<Srgb>::from_rgb8(v, 255 - v, (x % 2) * 255));
                        scene.fill_rect(&Rect::new(
                            f64::from(x) * 16.0,
                            0.0,
                            f64::from(x) * 16.0 + 16.0,
                            f64::from(height),
                        ));
                    }
                }
                Ok(())
            };
            let out = compositor.render(&plan, device, queue, page).unwrap();
            let (_, _, pixels) = readback_surface(device, queue, &out);
            let file = dir.join(format!("{name}-{shape_name}.rgba"));
            match std::fs::read(&file) {
                Ok(recorded) => assert!(recorded == pixels, "{name} {shape_name} changed"),
                Err(_) => std::fs::write(&file, &pixels).unwrap(),
            }
        }
    }
}

#[test]
fn a_merge_distance_past_the_cap_is_drawn_at_the_cap() {
    // Steps of 4 px: a theme's `spacing: 5` makes `glass-merge-8` as far as ten of them.
    let space = crate::protocol::SCALES
        .iter()
        .position(|(slot, _, _)| *slot == "space")
        .unwrap();
    let groups = |steps: u32| {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{flexDirection:'row',glassMerge:[{space},{steps},0]}}}},h('view',{{style:{{width:20,height:20,glass:'regular'}}}}))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(240, 80, 1.0).unwrap();
        list.retained.glass_groups.clone()
    };
    assert_eq!(groups(10), groups(8));
    assert_ne!(groups(8), groups(4));
}
