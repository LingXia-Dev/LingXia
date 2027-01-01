use crate::pixmap::Pixmap;
#[cfg(feature = "gpu")]
use crate::renderer::raster::exact::Exact;
use crate::{DisplayList, ViewSession, scene::image::Bitmap};
use std::collections::HashMap;

fn display(scale: f32, offset: f32) -> DisplayList {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{padding:4,backgroundColor:'#ffffff'}},h('scroll',{'data-testid':'scroll',style:{height:64,borderRadius:10,borderWidth:1,borderColor:'#555555'}},h('view',{style:{opacity:0.55,gap:2}},h('text',{style:{fontSize:12,fontFamily:'monospace'}},'UI'),h('image',{src:'photo',style:{width:24,height:16,borderRadius:3}}),h('vector',{paths:[{d:'M0 0L24 0L12 24Z'}],style:{width:20,height:12,color:'#0000ff'}}),h('view',{style:{height:80,backgroundColor:'#00aaff'}})),h('view',{style:{opacity:0.55,height:24,backgroundColor:'#ff0000'}})))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let layout = page.layout(96, 96, scale).unwrap();
    let id = layout
        .nodes
        .iter()
        .find_map(|node| node.scroll.as_ref().map(|scroll| scroll.id.clone()))
        .unwrap();
    let mut display = layout
        .retained
        .compose(&HashMap::from([(id, offset)]))
        .unwrap();
    let mut photo = Pixmap::new(4, 4);
    for (index, pixel) in photo
        .data_as_u8_slice_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        pixel.copy_from_slice(if index % 4 < 2 {
            &[200, 0, 0, 200]
        } else {
            &[0, 150, 0, 200]
        });
    }
    display
        .bind_images(&HashMap::from([(
            "photo".to_owned(),
            Bitmap::from_pixels(photo),
        )]))
        .unwrap();
    display
}

fn transformed_display(scale: f32, offset: f32, stretch: bool) -> DisplayList {
    use crate::animation::{Visual, interpolate::Transform};
    display(scale, offset).animate_for_test(
        2,
        Visual {
            opacity: Some(0.4),
            transforms: vec![
                Transform::Translate([7.0, 4.0]),
                Transform::Scale([0.8, if stretch { 0.6 } else { 0.8 }]),
            ],
            ..Default::default()
        },
    )
}

#[test]
fn transformed_paint_spans_preserve_cpu_text_images_and_clip_geometry() {
    for scale in [1.0, 1.5, 2.0] {
        for offset in [0.0, 12.0, 30.0] {
            for stretch in [false, true] {
                let expected = transformed_display(scale, offset, stretch)
                    .rasterize()
                    .unwrap();
                let actual = transformed_display(scale, offset, stretch)
                    .rasterize_composited()
                    .unwrap();
                let original = display(scale, offset).rasterize().unwrap();
                assert_ne!(
                    expected.pixels.data_as_u8_slice(),
                    original.pixels.data_as_u8_slice()
                );
                for (i, (a, b)) in actual
                    .pixels
                    .data_as_u8_slice()
                    .iter()
                    .zip(expected.pixels.data_as_u8_slice())
                    .enumerate()
                {
                    assert!(
                        a.abs_diff(*b) <= 2,
                        "scale={scale} offset={offset} stretch={stretch} byte={i}: {a} vs {b}"
                    );
                }
            }
        }
    }
}

#[test]
fn display_plan_preserves_cpu_text_images_clipping_opacity_and_retained_scroll() {
    for scale in [1.0, 1.5, 2.0] {
        for offset in [0.0, 12.0, 30.0] {
            let expected = display(scale, offset).rasterize().unwrap();
            let actual = display(scale, offset).rasterize_composited().unwrap();
            assert_eq!(
                serde_json::to_value(&actual.nodes).unwrap(),
                serde_json::to_value(&expected.nodes).unwrap()
            );
            for (index, (actual, expected)) in actual
                .pixels
                .data_as_u8_slice()
                .iter()
                .zip(expected.pixels.data_as_u8_slice())
                .enumerate()
            {
                assert!(
                    actual.abs_diff(*expected) <= 2,
                    "scale={scale} offset={offset} byte={index}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn display_plan_preserves_gpu_text_images_clipping_opacity_and_retained_scroll() {
    use crate::{
        renderer::backdrop_tests::readback,
        scene::composite::{Plan, Step},
    };
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    for scale in [1.0, 1.5, 2.0] {
        for offset in [0.0, 12.0, 30.0] {
            for transformed in [None, Some(false), Some(true)] {
                let display = match transformed {
                    Some(stretch) => transformed_display(scale, offset, stretch),
                    None => display(scale, offset),
                };
                let plan = Plan::new(96, 96, 1, vec![Step::Draw(0..1)]).unwrap();
                let mut glyph_cache = glifo::GlyphPrepCache::default();
                let mut glyph_images = HashMap::new();
                let mut textures = crate::renderer::gpu::images::ImageTextures::default();
                let image_ids = display
                    .bitmaps()
                    .map(|bitmap| {
                        (
                            std::sync::Arc::as_ptr(bitmap.pixels()) as usize,
                            crate::renderer::gpu::text::source(bitmap.pixels()),
                        )
                    })
                    .collect();
                // Text goes through the glyph atlas as in the composed render: this compares
                // compositing, not two text rasterisers.
                let renderer = compositor.scene_renderer();
                let flat = compositor
                    .render(&plan, device, queue, |_, _, scene, bindings| {
                        renderer.with_resources(
                            device,
                            queue,
                            scene.width(),
                            scene.height(),
                            |resources| {
                                display.sparse_scene(
                                    &mut crate::renderer::gpu::text::Glyphs {
                                        prep: &mut glyph_cache,
                                        atlas: Some(resources),
                                    },
                                    scene,
                                    &image_ids,
                                    &mut glyph_images,
                                )
                            },
                        )??;
                        *bindings = textures.bindings(
                            device,
                            queue,
                            display
                                .bitmaps()
                                .map(|bitmap| bitmap.pixels().clone())
                                .chain(glyph_images.values().cloned()),
                        )?;
                        Ok(())
                    })
                    .unwrap();
                let expected = readback(device, queue, flat.texture());
                drop(flat);
                let composed = compositor.render_display(&display, device, queue).unwrap();
                let actual = readback(device, queue, composed.texture());
                // The composed path draws through an offscreen layer and an image composite, one
                // more premultiplied rounding than the flat render.
                for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
                    assert!(
                        actual.abs_diff(*expected) <= 4,
                        "scale={scale} offset={offset} transformed={transformed:?} byte={index}: {actual} vs {expected}"
                    );
                }
            }
        }
    }
}

fn backdrop_display(scale: f32, offset: f32) -> DisplayList {
    let module = crate::session::tests::source(
        "function render(){return h('scroll',{style:{height:72,backgroundColor:'#ffffff',borderRadius:6}},h('view',{style:{display:'grid',height:160}},h('view',{style:{gridColumn:'1',gridRow:'1',width:80,height:160,backgroundColor:'#0000ff'}}),h('view',{style:{gridColumn:'1',gridRow:'1',width:32,height:160,backgroundColor:'#ff0000'}}),h('view',{'data-testid':'glass',style:{gridColumn:'1',gridRow:'1',left:8,top:12,width:48,height:40,borderRadius:4,backdropFilter:'blur(4px) saturate(0)'}},h('view',{style:{width:8,height:8,backgroundColor:'#00ff00'}}))))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(96, 96, scale).unwrap();
    let id = display.nodes[0].scroll.as_ref().unwrap().id.clone();
    display
        .retained
        .compose(&HashMap::from([(id, offset)]))
        .unwrap()
}

#[test]
fn authored_backdrop_preserves_foreground_and_scroll_scope() {
    use crate::scene::composite::{Layer, Step};
    for scale in [1.0, 1.5, 2.0] {
        for offset in [0.0, 12.0, 30.0] {
            let display = backdrop_display(scale, offset);
            assert!(display.requires_composition());
            let plan = display.composition_plan().unwrap();
            let mut clip_seen = false;
            let mut backdrop_seen = false;
            for step in plan.steps() {
                match step {
                    Step::Push(Layer::Clip(_)) => clip_seen = true,
                    Step::Push(Layer::Backdrop { clip, blur, .. }) => {
                        assert!(clip_seen);
                        assert_eq!(*blur, 4.0 * scale);
                        assert_eq!(clip.bounds[1], (12.0 - offset) * scale);
                        backdrop_seen = true;
                    }
                    _ => {}
                }
            }
            assert!(backdrop_seen);
            let frame = display.rasterize().unwrap();
            if scale == 1.0 && offset == 0.0 {
                let pixel = |x: usize, y: usize| {
                    &frame.pixels.data_as_u8_slice()[(y * 96 + x) * 4..(y * 96 + x) * 4 + 4]
                };
                assert_eq!(
                    pixel(12, 16),
                    &[0, 255, 0, 255],
                    "foreground stays sharp and saturated"
                );
                let gray = pixel(24, 32);
                assert!(gray[0].abs_diff(gray[1]) <= 1 && gray[1].abs_diff(gray[2]) <= 1);
                assert_eq!(
                    pixel(4, 32),
                    &[255, 0, 0, 255],
                    "outside owner remains unfiltered"
                );
            }
        }
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter"]
fn authored_backdrop_gpu_matches_cpu_across_retained_scroll() {
    let _exact = Exact::hold();
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    for scale in [1.0, 1.5, 2.0] {
        for offset in [0.0, 12.0, 30.0] {
            let display = backdrop_display(scale, offset);
            let output = compositor.render_display(&display, device, queue).unwrap();
            let actual = crate::renderer::backdrop_tests::readback(device, queue, output.texture());
            let expected = display.rasterize().unwrap();
            matches_backdrop_cpu(
                &actual,
                &expected,
                scale,
                &format!("scale={scale} offset={offset}"),
            );
        }
    }
}

/// The GPU frame of [`backdrop_display`] against the CPU's. A wide blur is filtered small and
/// stretched back; the GPU averages the area it reduces where the CPU samples it bilinearly,
/// so blurred edges differ a little more. On the scroll's rounded corners the GPU clips each
/// overlapping fill on its own, as the flat path does, where the CPU clips the group once; glass
/// that reaches such a corner spreads the difference inward.
#[cfg(feature = "gpu")]
fn matches_backdrop_cpu(actual: &[u8], expected: &crate::Frame, scale: f32, what: &str) {
    let radius = 6.0 * scale;
    let bottom = 72.0 * scale;
    let on_corner = |x: usize, y: usize| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let cx = if px < radius {
            radius
        } else if px > 96.0 - radius {
            96.0 - radius
        } else {
            return false;
        };
        let cy = if py < radius {
            radius
        } else if py > bottom - radius && py < bottom {
            bottom - radius
        } else {
            return false;
        };
        ((px - cx).hypot(py - cy) - radius).abs() < 1.0
    };
    let near_corner = |x: usize, y: usize| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        px.min(96.0 - px) < 2.0 * radius && py.min((bottom - py).abs()) < 2.0 * radius
    };
    for (index, (a, b)) in actual
        .as_chunks::<512>()
        .0
        .iter()
        .flat_map(|row| row[..96 * 4].iter())
        .zip(expected.pixels.data_as_u8_slice())
        .enumerate()
    {
        let (x, y) = (index / 4 % 96, index / 4 / 96);
        if on_corner(x, y) {
            continue;
        }
        let limit = if near_corner(x, y) { 12 } else { 6 };
        assert!(a.abs_diff(*b) <= limit, "{what} byte={index}: {a} vs {b}");
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
fn shared_renderer_preserves_interleaved_page_pixels_and_retained_outputs() {
    use crate::{renderer::backdrop_tests::readback, renderer::gpu::composite::Compositor};
    let domain = crate::renderer::gpu::Context::default();
    let id = pollster::block_on(domain.lock().unwrap().device(None)).expect("GPU adapter required");
    let engine = domain.renderer(id).unwrap();
    let second_engine = domain.renderer(id).unwrap();
    assert_eq!(domain.renderer_count().unwrap(), 1);
    let context = domain.lock().unwrap();
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut changed_image = display(1.5, 12.0);
    let mut photo = Pixmap::new(4, 4);
    for pixel in photo.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[0, 0, 220, 220]);
    }
    changed_image
        .bind_images(&HashMap::from([(
            "photo".into(),
            Bitmap::from_pixels(photo),
        )]))
        .unwrap();
    let pages = [
        display(1.0, 0.0),
        changed_image,
        backdrop_display(1.0, 0.0),
        backdrop_display(2.0, 30.0),
    ];
    let expected: Vec<_> = pages
        .iter()
        .map(|page| {
            let mut isolated = Compositor::new(device);
            let output = isolated.render_display(page, device, queue).unwrap();
            readback(device, queue, output.texture())
        })
        .collect();
    let mut left = Compositor::with_renderer(engine.clone());
    let mut right = Compositor::with_renderer(second_engine);
    let mut retained = Vec::new();
    for round in 0..3 {
        for (index, page) in pages.iter().enumerate() {
            let compositor = if index % 2 == 0 {
                &mut left
            } else {
                &mut right
            };
            let output = compositor.render_display(page, device, queue).unwrap();
            retained.push((index, output));
        }
        left.clear();
        if round == 1 {
            // Destroy a page while another page and earlier submitted outputs survive.
            left = Compositor::with_renderer(engine.clone());
        }
    }
    drop(left);
    drop(right);
    for (index, output) in retained {
        assert_eq!(
            readback(device, queue, output.texture()),
            expected[index],
            "shared renderer must not substitute another page's images, text, clips or filters"
        );
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter"]
fn a_backdrop_is_filtered_again_only_when_what_lies_beneath_changes() {
    let _exact = Exact::hold();
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    let mut frame = |offset: f32| {
        let display = backdrop_display(2.0, offset);
        let output = compositor.render_display(&display, device, queue).unwrap();
        let actual = crate::renderer::backdrop_tests::readback(device, queue, output.texture());
        let expected = display.rasterize().unwrap();
        matches_backdrop_cpu(&actual, &expected, 2.0, &format!("offset {offset}"));
        compositor.backdrop_filters()
    };
    assert_eq!(frame(0.0), 1);
    // The same content beneath, as when only something above the glass changed.
    assert_eq!(frame(0.0), 1, "the cached image is composited");
    // Scrolling the content under the glass changes what it shows.
    assert_eq!(frame(12.0), 2);
    assert_eq!(compositor.cached_backdrops().0, 2);
    compositor.clear();
    assert_eq!(compositor.cached_backdrops(), (0, 0));
}

#[cfg(feature = "gpu")]
fn sibling_groups(backdrop: bool) -> DisplayList {
    let glass = if backdrop {
        ",h('view',{style:{position:'absolute',left:8,top:30,width:60,height:30,backdropFilter:'blur(3px)'}})"
    } else {
        ""
    };
    let module = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{style:{{height:96,backgroundColor:'#ffffff'}}}},h('view',{{style:{{height:10,backgroundColor:'#ff0000'}}}}),h('view',{{style:{{filter:'blur(1px)',height:10,backgroundColor:'#0000ff',borderWidth:2,borderColor:'#000000'}}}},h('view',{{style:{{height:4,backgroundColor:'#ff00ff'}}}})),h('view',{{style:{{height:10,backgroundColor:'#00ff00'}}}}),h('view',{{style:{{filter:'blur(1px)',height:10,backgroundColor:'#ffff00',borderWidth:2,borderColor:'#000000'}}}},h('view',{{style:{{height:4,backgroundColor:'#ff00ff'}}}})){glass},h('view',{{style:{{height:10,backgroundColor:'#ff0000'}}}}),h('view',{{style:{{filter:'blur(1px)',height:10,backgroundColor:'#00ffff',borderWidth:2,borderColor:'#000000'}}}},h('view',{{style:{{height:4,backgroundColor:'#ff00ff'}}}})))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(96, 96, 1.0).unwrap()
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter"]
fn sibling_groups_share_one_pass_into_the_surface_they_sit_in() {
    let _exact = Exact::hold();
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
    // Each group draws its own pass; the root's spans and the three composites share one,
    // and a backdrop capture splits the root once more. Blurs are not scene draws.
    for (backdrop, draws) in [(false, 4), (true, 5)] {
        let display = sibling_groups(backdrop);
        let output = compositor.render_display(&display, device, queue).unwrap();
        assert_eq!(compositor.stats().draws, draws, "backdrop={backdrop}");
        let records = compositor.draws();
        assert_eq!(records.len(), draws as usize, "backdrop={backdrop}");
        assert_eq!(records.last().map(|r| r.kind), Some("root"));
        assert!(records.iter().any(|r| r.kind == "layer"));
        let actual = crate::renderer::backdrop_tests::readback(device, queue, output.texture());
        let expected = display.rasterize().unwrap();
        for (index, (a, b)) in actual
            .as_chunks::<512>()
            .0
            .iter()
            .flat_map(|row| row[..96 * 4].iter())
            .zip(expected.pixels.data_as_u8_slice())
            .enumerate()
        {
            // The first rows under the glass's top edge differ a little more.
            assert!(
                a.abs_diff(*b) <= if backdrop { 10 } else { 6 },
                "backdrop={backdrop} byte={index}: {a} vs {b}"
            );
        }
    }
}

#[test]
fn a_fill_that_covers_another_leaves_no_seam_at_a_fractional_scale() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{padding:1,backgroundColor:'#ffffff'}},h('view',{style:{display:'grid',width:31,height:11}},h('view',{style:{gridColumn:'1',gridRow:'1',width:31,height:11,backgroundColor:'#ff0000'}}),h('view',{style:{gridColumn:'1',gridRow:'1',width:31,height:11,backgroundColor:'#ffffff'}})))}",
    );
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let mut page = ViewSession::new(&module).unwrap();
        let layout = page.layout(48, 24, scale).unwrap();
        let frame = layout
            .retained
            .compose(&HashMap::new())
            .unwrap()
            .rasterize()
            .unwrap();
        let bleed = frame
            .pixels
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .position(|pixel| pixel[0].saturating_sub(pixel[1]) > 4);
        assert_eq!(bleed, None, "the red underlay shows at scale {scale}");
    }
}

#[test]
fn a_clipped_fill_that_covers_its_clip_leaves_no_seam_at_a_fractional_scale() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{padding:1,backgroundColor:'#ffffff'}},h('view',{style:{width:31,height:11,overflow:'hidden',borderRadius:0,backgroundColor:'#ff0000'}},h('view',{style:{width:31,height:11,backgroundColor:'#ffffff'}})))}",
    );
    for scale in [1.25, 1.5, 1.75] {
        let mut page = ViewSession::new(&module).unwrap();
        let layout = page.layout(48, 24, scale).unwrap();
        let frame = layout
            .retained
            .compose(&HashMap::new())
            .unwrap()
            .rasterize()
            .unwrap();
        let bleed = frame
            .pixels
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .position(|pixel| pixel[0].saturating_sub(pixel[1]) > 4);
        assert_eq!(bleed, None, "the red clip owner shows at scale {scale}");
    }
}

#[cfg(feature = "gpu")]
fn glass_page(label: &str, under: &str) -> DisplayList {
    let module = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{style:{{height:96,backgroundColor:'#ffffff'}}}},h('text',{{}},'{label}'),h('view',{{style:{{height:30,backgroundColor:'#3366ff'}}}}),h('view',{{style:{{position:'absolute',left:10,top:56,width:40,height:24,backgroundColor:'{under}'}}}}),h('view',{{style:{{position:'absolute',left:0,top:64,width:96,height:28,backgroundColor:'#ffffff80',backdropFilter:'blur(6px)'}}}},h('text',{{}},'Tabs')))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(96, 96, 1.0).unwrap()
}

/// Glass cut off by its scroll's edge, just above a box outside that scroll.
#[cfg(feature = "gpu")]
fn cut_glass_page(under: &str, glass: &str) -> DisplayList {
    let module = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{style:{{height:96,backgroundColor:'#ffffff'}}}},h('view',{{style:{{position:'absolute',left:10,top:62,width:60,height:24,backgroundColor:'{under}'}}}}),h('view',{{style:{{position:'absolute',left:0,top:0,width:96,height:60,overflow:'hidden'}}}},h('view',{{style:{{position:'absolute',left:4,top:40,width:80,height:40,{glass}}}}})))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(96, 96, 1.0).unwrap()
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter"]
fn glass_cut_off_by_a_clip_follows_what_changes_past_it() {
    use crate::renderer::gpu::composite::{Compositor, Kept};
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    for glass in ["glass:'regular'", "backdropFilter:'blur(12px)'"] {
        let mut kept = Compositor::new(device);
        let before = cut_glass_page("#ff0000", glass);
        let surface = kept.render_display(&before, device, queue).unwrap();
        let after = cut_glass_page("#0000ff", glass);
        let Some(boxes) = after.damage_since(&before, false) else {
            continue;
        };
        let over = Kept {
            surface,
            boxes,
            canvas: after.canvas,
        };
        let actual = kept
            .render_display_over(&after, device, queue, Some(over))
            .unwrap();
        let actual = crate::renderer::backdrop_tests::readback(device, queue, actual.texture());
        let whole = Compositor::new(device)
            .render_display(&after, device, queue)
            .unwrap();
        let whole = crate::renderer::backdrop_tests::readback(device, queue, whole.texture());
        let worst = actual.iter().zip(&whole).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(worst <= Some(2), "{glass}: off by {worst:?}");
    }
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires a GPU adapter"]
fn a_composited_frame_drawn_over_the_last_where_it_changed_matches_it_drawn_whole() {
    use crate::renderer::gpu::composite::{Compositor, Kept};
    let domain = crate::renderer::gpu::Context::default();
    let mut context = domain.lock().unwrap();
    let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
    let device = &context.devices[id].device;
    let queue = &context.devices[id].queue;
    let (mut kept, mut whole) = (Compositor::new(device), Compositor::new(device));
    let mut previous = None;
    let mut partial = 0;
    // Text away from the glass, a box under it, then nothing.
    for (label, under) in [
        ("One", "#ff0000"),
        ("Two two", "#ff0000"),
        ("Two two", "#00aa00"),
        ("Two two", "#00aa00"),
    ] {
        let display = glass_page(label, under);
        assert!(display.requires_composition());
        let over = previous
            .take()
            .and_then(|(list, surface): (DisplayList, _)| {
                display.damage_since(&list, false).map(|boxes| Kept {
                    surface,
                    boxes,
                    canvas: display.canvas,
                })
            });
        if over.is_some() {
            partial += 1;
        }
        let output = match over {
            Some(over) if over.boxes.is_empty() => over.surface,
            over => kept
                .render_display_over(&display, device, queue, over)
                .unwrap(),
        };
        let actual = crate::renderer::backdrop_tests::readback(device, queue, output.texture());
        let expected = whole.render_display(&display, device, queue).unwrap();
        let expected = crate::renderer::backdrop_tests::readback(device, queue, expected.texture());
        let worst = actual
            .iter()
            .zip(&expected)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 2, "{label} over {under}: off by {worst}");
        previous = Some((display, output));
    }
    assert_eq!(
        partial, 3,
        "every frame after the first drew only its changes"
    );
}
