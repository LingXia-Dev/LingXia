//! The ring on this Mac's Metal: a page device draws, the UI device reads the same memory.
use super::*;

fn devices() -> Option<(wgpu::Device, wgpu::Queue, wgpu::Device, wgpu::Queue)> {
    let published = crate::webgpu::adapter::publish_for_tests()?;
    let open = || pollster::block_on(published.adapter.request_device(&Default::default())).ok();
    let (page, page_queue) = open()?;
    let (ui, ui_queue) = open()?;
    Some((page, page_queue, ui, ui_queue))
}

fn desc(size: [u32; 2]) -> SlotDesc {
    SlotDesc {
        size,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: vec![wgpu::TextureFormat::Bgra8UnormSrgb],
    }
}

fn clear(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, color: wgpu::Color) {
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    queue.submit([encoder.finish()]);
}

/// The first pixel of `texture`, read on `device`.
fn pixel(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> [u8; 4] {
    let bytes = pixel_bytes(device, queue, texture, 4);
    [bytes[0], bytes[1], bytes[2], bytes[3]]
}

fn pixel_bytes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    bytes: u64,
) -> Vec<u8> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    buffer.get_mapped_range(..bytes).unwrap().to_vec()
}

#[test]
fn a_frame_drawn_on_the_page_device_shows_on_the_ui_device_without_a_copy() {
    let Some((page, page_queue, ui, ui_queue)) = devices() else {
        return;
    };
    let ring = ring("test:ring:share").unwrap();
    ring.configure(desc([8, 8]), false);
    assert!(!ring.has_new(0));
    let limit = page.limits().max_texture_dimension_2d;
    let error = ring
        .acquire(&page, [limit + 1, 8], 1.5)
        .unwrap_err()
        .to_string();
    assert!(error.contains(&format!("{}x8", limit + 1)) && error.contains(&limit.to_string()));
    let (index, texture) = ring.acquire(&page, [8, 8], 1.5).unwrap();
    assert_eq!(texture.size().width, 8);
    // The srgb view the page may make, on a slot made for it.
    let _ = texture.create_view(&wgpu::TextureViewDescriptor {
        format: Some(wgpu::TextureFormat::Bgra8UnormSrgb),
        ..Default::default()
    });
    clear(
        &page,
        &page_queue,
        &texture,
        wgpu::Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        },
    );
    ring.present(index, &page_queue).unwrap();
    page.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    assert!(ring.has_new(0), "finished once the page queue did its work");
    let (shown, seq) = ring.take(&ui, 0).unwrap().unwrap();
    assert_eq!(
        [shown.width(), shown.height()],
        [8, 8],
        "the buffer, at its own size"
    );
    assert_eq!(ring.scale(), 1.5, "shown at the canvas's scale");
    // BGRA: blue, green, red, alpha.
    assert_eq!(
        pixel(&ui, &ui_queue, &shown),
        [0, 0, 255, 128],
        "premultiplied keeps alpha"
    );
    assert!(!ring.has_new(seq));
    // A player opened later (the old one closed while hidden) takes the frame on show.
    assert!(ring.has_new(0));
    assert!(ring.take(&ui, 0).unwrap().is_some());
    forget("test:ring:share");
}

#[test]
fn an_opaque_canvas_shows_with_alpha_one() {
    let Some((page, page_queue, ui, ui_queue)) = devices() else {
        return;
    };
    let ring = ring("test:ring:opaque").unwrap();
    ring.configure(desc([4, 4]), true);
    let (index, texture) = ring.acquire(&page, [4, 4], 1.0).unwrap();
    clear(
        &page,
        &page_queue,
        &texture,
        wgpu::Color {
            r: 0.0,
            g: 1.0,
            b: 0.0,
            a: 0.0,
        },
    );
    ring.present(index, &page_queue).unwrap();
    page.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let (shown, _) = ring.take(&ui, 0).unwrap().unwrap();
    assert_eq!(pixel(&ui, &ui_queue, &shown), [0, 255, 0, 255]);
    forget("test:ring:opaque");
}

#[test]
fn slots_are_reused_only_after_the_compositor_lets_them_go_and_a_resize_remakes_them() {
    let Some((page, page_queue, ui, _)) = devices() else {
        return;
    };
    let ring = ring("test:ring:reuse").unwrap();
    ring.configure(desc([4, 4]), false);
    let frame = |ring: &Arc<Ring>, size: [u32; 2]| {
        let (index, texture) = ring.acquire(&page, size, 1.0).unwrap();
        clear(&page, &page_queue, &texture, wgpu::Color::BLACK);
        ring.present(index, &page_queue).unwrap();
        page.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        index
    };
    let mut seen = 0;
    let mut take = |ring: &Arc<Ring>| {
        seen = ring.take(&ui, seen).unwrap().unwrap().1;
    };
    let a = frame(&ring, [4, 4]);
    take(&ring);
    let b = frame(&ring, [4, 4]);
    assert_ne!(a, b, "the shown slot is not drawn into");
    take(&ring);
    let c = frame(&ring, [4, 4]);
    assert!(
        c != a && c != b,
        "nor the one shown before it, which a UI frame may still sample"
    );
    take(&ring);
    // Now the slot shown two frames ago is free again.
    assert_eq!(
        ring.states().iter().filter(|s| **s == State::Free).count(),
        1
    );
    // Frames drawn and never taken: the newest is never drawn over, the older one is.
    let d = frame(&ring, [4, 4]);
    let e = frame(&ring, [4, 4]);
    assert_ne!(d, e, "the newest finished frame waits for the compositor");
    let f = frame(&ring, [4, 4]);
    assert_eq!(f, d, "the oldest untaken frame's slot is drawn again");
    assert_eq!(ring.states().len(), 4);
    let (_, resized) = ring.acquire(&page, [6, 4], 1.0).unwrap();
    assert_eq!(resized.size().width, 6);
    assert_eq!(ring.states().len(), 1, "a resize remakes the slots");
    forget("test:ring:reuse");
    assert!(RINGS.lock().unwrap().get("test:ring:reuse").is_none());
}

/// D9: a device that ends leaves its last frame on show until a replacement's frame has shown,
/// and a resize keeps it the same way.
#[test]
fn the_frame_on_show_outlives_its_device_until_a_replacement_shows() {
    let Some((page, page_queue, ui, ui_queue)) = devices() else {
        return;
    };
    let ring = ring("test:ring:lost").unwrap();
    ring.configure(desc([4, 4]), true);
    let draw = |device: &wgpu::Device, queue: &wgpu::Queue, color: wgpu::Color| {
        let (index, texture) = ring.acquire(device, [4, 4], 1.0).unwrap();
        clear(device, queue, &texture, color);
        ring.present(index, queue).unwrap();
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    draw(&page, &page_queue, wgpu::Color::RED);
    let (_, seen) = ring.take(&ui, 0).unwrap().unwrap();
    forget_device(&page);
    drop((page, page_queue));
    assert!(existing("test:ring:lost").is_some(), "the ring stays");
    assert!(ring.keeps());
    // A compositor that reopens (or a new UI device) still gets the last frame.
    let (shown, _) = ring
        .take(&ui, 0)
        .unwrap()
        .expect("the last frame is still composited");
    assert_eq!(pixel(&ui, &ui_queue, &shown), [0, 0, 255, 255]);
    assert!(!ring.has_new(seen));
    // The replacement draws: its first frame shows, and the kept one goes one show later.
    let (page, page_queue, _, _) = devices().unwrap();
    draw(&page, &page_queue, wgpu::Color::GREEN);
    let (shown, seen) = ring.take(&ui, seen).unwrap().unwrap();
    assert_eq!(pixel(&ui, &ui_queue, &shown), [0, 255, 0, 255]);
    assert!(ring.keeps(), "an in-flight UI frame may still sample it");
    draw(&page, &page_queue, wgpu::Color::BLUE);
    ring.take(&ui, seen).unwrap().unwrap();
    assert!(!ring.keeps());
    // A resize keeps the frame on show the same way.
    let (index, texture) = ring.acquire(&page, [6, 6], 1.0).unwrap();
    assert!(ring.keeps());
    clear(&page, &page_queue, &texture, wgpu::Color::RED);
    ring.present(index, &page_queue).unwrap();
    forget("test:ring:lost");
}

/// D6: a float canvas shows with `standard` tone mapping: each channel clamped to 0…1 in place.
#[test]
fn a_float_canvas_is_clamped_before_it_shows() {
    let Some((page, page_queue, ui, ui_queue)) = devices() else {
        return;
    };
    let ring = ring("test:ring:float").unwrap();
    let mut float = desc([4, 4]);
    float.format = wgpu::TextureFormat::Rgba16Float;
    float.view_formats.clear();
    ring.configure(float, false);
    let (index, texture) = ring.acquire(&page, [4, 4], 1.0).unwrap();
    clear(
        &page,
        &page_queue,
        &texture,
        wgpu::Color {
            r: 4.0,
            g: -1.0,
            b: 0.5,
            a: 1.0,
        },
    );
    ring.present(index, &page_queue).unwrap();
    page.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let (shown, _) = ring.take(&ui, 0).unwrap().unwrap();
    let raw = pixel_bytes(&ui, &ui_queue, &shown, 8);
    let half = |at: usize| f16(u16::from_le_bytes([raw[at], raw[at + 1]]));
    assert_eq!([half(0), half(2), half(4), half(6)], [1.0, 0.0, 0.5, 1.0]);
    forget("test:ring:float");
}

/// An IEEE half as f32.
fn f16(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f32::from(bits & 0x3ff);
    sign * match exponent {
        0 => fraction / 1024.0 * 2f32.powi(-14),
        _ => (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
    }
}

/// A page texture of a format the slot does not have (BGRA, float) copies into an RGBA8 slot with
/// each channel where it belongs; float values past 1 land as 1.
#[test]
fn a_frame_of_another_format_copies_into_an_rgba_slot_with_its_colours() {
    let Some((device, queue, ..)) = devices() else {
        return;
    };
    let texture = |format| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let slot = texture(wgpu::TextureFormat::Rgba8Unorm);
    for (format, color) in [
        (wgpu::TextureFormat::Bgra8Unorm, [1.0, 0.2, 0.0, 1.0]),
        (wgpu::TextureFormat::Rgba16Float, [2.0, 0.2, 0.0, 0.6]),
    ] {
        let page = texture(format);
        clear(
            &device,
            &queue,
            &page,
            wgpu::Color {
                r: color[0],
                g: color[1],
                b: color[2],
                a: color[3],
            },
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        copy_frame(&device, &mut encoder, &page, &slot);
        queue.submit([encoder.finish()]);
        let alpha = if format == wgpu::TextureFormat::Bgra8Unorm {
            255
        } else {
            153
        };
        assert_eq!(
            pixel(&device, &queue, &slot),
            [255, 51, 0, alpha],
            "{format:?}"
        );
    }
}
