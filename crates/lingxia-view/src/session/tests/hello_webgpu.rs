//! Every page of the hello-webgpu fixture, built as the CLI builds it, running on this machine's
//! GPU: `requestAnimationFrame` drives the frames, and the canvas's frames reach the compositor.
use crate::ViewSession;
use std::time::Duration;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The fixture's pages, built by the page compiler into a temporary directory; `None` where the
/// fixture's packages are not installed (`npm ci` in lingxia-sdk/fixtures/hello-webgpu).
fn built(pages: &[&str]) -> Option<Vec<String>> {
    let fixture = std::path::Path::new(ROOT).join("lingxia-sdk/fixtures/hello-webgpu");
    if !fixture.join("node_modules/three").exists() {
        eprintln!(
            "hello-webgpu: npm ci in {} to run this test",
            fixture.display()
        );
        return None;
    }
    static BUILD_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let out = std::env::temp_dir().join(format!(
        "lingxia-hello-webgpu-{}-{}",
        std::process::id(),
        BUILD_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));
    let list: Vec<String> = pages
        .iter()
        .map(|page| format!("pages/{page}/index.tsx"))
        .collect();
    let compiler = std::path::Path::new(ROOT).join("packages/lingxia-view/compiler/index.mjs");
    let script = format!(
        "const {{ pathToFileURL }} = await import('node:url'); \
         const {{ buildPages }} = await import(pathToFileURL({:?}).href); \
         await buildPages({:?}, {list:?}, {:?}, {{}}, {{ dev: true, chunks: false, messages: null, inputsRecord: {:?} }});",
        compiler,
        fixture,
        out.join("dist"),
        out.join("inputs.json"),
    );
    let status = std::process::Command::new("node")
        .args(["--input-type=module", "--eval", &script])
        .status()
        .expect("node builds the fixture");
    assert!(status.success(), "the hello-webgpu pages compile");
    let modules = pages
        .iter()
        .map(|page| {
            std::fs::read_to_string(out.join(format!("dist/pages/{page}/index.js"))).unwrap()
        })
        .collect();
    let _ = std::fs::remove_dir_all(&out);
    Some(modules)
}

fn eval(page: &ViewSession, source: &str) -> String {
    page.execute(|| {
        page.context
            .eval::<String>(rong::Source::from_bytes(source))
            .map_err(|e| crate::engine::js_error(&page.context, e))
    })
    .unwrap()
}

/// Shows `module` at 200×200 pt, scale 2.
fn open(module: &str) -> ViewSession {
    let mut page = ViewSession::new(module).unwrap();
    page.set_animation_surface(
        Some(crate::session::lifecycle::SurfaceTicket::new(1)),
        Duration::ZERO,
    )
    .unwrap();
    page.eval("__lingxiaGpuCanvasVisible(true)").unwrap();
    page
}

/// Runs frames 16 ms apart, as the host runs them (page tasks, GPU callbacks and
/// `requestAnimationFrame`), until `done` holds or `most` frames ran; answers how many ran.
fn frames(
    page: &mut ViewSession,
    from: &mut u64,
    most: u64,
    done: impl Fn(&ViewSession) -> bool,
) -> u64 {
    for n in 0..most {
        let now = Duration::from_millis(16 * *from);
        *from += 1;
        page.prepare_view_animated(200, 200, 2.0, true, None, now, Ok)
            .unwrap();
        page.report_frame_events().unwrap();
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        serve(page);
        page.run_standard_timers().unwrap();
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        if done(page) {
            return n + 1;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    most
}

/// The host's part between frames: package files from the fixture, and image decodes.
fn serve(page: &mut ViewSession) {
    let fixture = std::path::Path::new(ROOT).join("lingxia-sdk/fixtures/hello-webgpu");
    for (id, path, _) in page.take_fetches() {
        let bytes = std::fs::read(fixture.join(&path)).map_err(|e| e.to_string());
        page.fetch_loaded(id, bytes).unwrap();
    }
    for decode in page.take_bitmap_decodes() {
        let job = decode.job;
        let decoded = decode.run();
        page.bitmap_decoded(job, decoded).unwrap();
    }
}

/// A page shown and run until its canvas shows a frame, then `more` frames on.
fn run(module: &str, more: u64) -> ViewSession {
    let mut page = open(module);
    let mut at = 0;
    frames(&mut page, &mut at, 600, has_frame);
    frames(&mut page, &mut at, more, |_| false);
    page
}

/// Whether the page's WebGPU canvas has a frame for the compositor.
fn has_frame(page: &ViewSession) -> bool {
    crate::webgpu::ring::keys_of(page.renderer.videos.scope())
        .iter()
        .filter(|key| !key.ends_with(":-1"))
        .filter_map(|key| crate::webgpu::ring::existing(key))
        .any(|ring| ring.has_new(0))
}

/// The newest frame of the page's one WebGPU canvas as tightly packed RGBA8 pixels.
fn shown_rgba(page: &ViewSession) -> Result<(u32, u32, Vec<u8>), String> {
    let keys = crate::webgpu::ring::keys_of(page.renderer.videos.scope());
    let key = keys
        .iter()
        .find(|key| !key.ends_with(":-1"))
        .ok_or(format!("no canvas ring among {keys:?}"))?;
    let ring = crate::webgpu::ring::existing(key).ok_or("the ring went")?;
    let published = crate::webgpu::adapter::publish_for_tests().ok_or("no adapter")?;
    let (ui, queue) = pollster::block_on(published.adapter.request_device(&Default::default()))
        .map_err(|e| e.to_string())?;
    let (texture, _) = ring
        .take(&ui, 0)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("no frame to take: {}", ring.describe()))?;
    let [width, height] = [texture.width(), texture.height()];
    let row = (width * 4).div_ceil(256) * 256;
    let buffer = ui.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ui.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    ui.poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| e.to_string())?;
    let bytes = buffer
        .get_mapped_range(..)
        .map_err(|e| e.to_string())?
        .to_vec();
    let bgra = matches!(
        texture.format(),
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let start = (y * row) as usize;
        for chunk in bytes[start..start + (width * 4) as usize]
            .as_chunks::<4>()
            .0
        {
            if bgra {
                rgba.extend_from_slice(&[chunk[2], chunk[1], chunk[0], chunk[3]]);
            } else {
                rgba.extend_from_slice(chunk);
            }
        }
    }
    Ok((width, height, rgba))
}

type ShownFrame = ([u32; 2], [u8; 4], [u8; 4]);

/// The newest frame of the page's one WebGPU canvas, as the compositor takes it: its size and its
/// centre and corner pixels (BGRA).
fn shown(page: &ViewSession) -> Result<ShownFrame, String> {
    let keys = crate::webgpu::ring::keys_of(page.renderer.videos.scope());
    let key = keys
        .iter()
        .find(|key| !key.ends_with(":-1"))
        .ok_or(format!("no canvas ring among {keys:?}"))?;
    let ring = crate::webgpu::ring::existing(key).ok_or("the ring went")?;
    let published = crate::webgpu::adapter::publish_for_tests().ok_or("no adapter")?;
    let (ui, queue) = pollster::block_on(published.adapter.request_device(&Default::default()))
        .map_err(|e| e.to_string())?;
    let (texture, _) = ring
        .take(&ui, 0)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("no frame to take: {}", ring.describe()))?;
    let [width, height] = [texture.width(), texture.height()];
    let row = (width * 4).div_ceil(256) * 256;
    let buffer = ui.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ui.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    ui.poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| e.to_string())?;
    let bytes = buffer
        .get_mapped_range(..)
        .map_err(|e| e.to_string())?
        .to_vec();
    let at = |x: u32, y: u32| {
        let i = (y * row + x * 4) as usize;
        [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]
    };
    Ok(([width, height], at(width / 2, height / 2), at(1, 1)))
}

#[test]
fn every_hello_webgpu_page_runs() {
    // ViewWorker runs on an 8 MiB stack; Windows debug test threads default to 1-2 MiB, which
    // overflows QuickJS's stack budget inside Three.js TSL shader compilation.
    std::thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(run_every_hello_webgpu_page)
        .unwrap()
        .join()
        .unwrap();
}

fn run_every_hello_webgpu_page() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    let Some(modules) = built(&[
        "triangle",
        "three",
        "three-msaa",
        "bench",
        "starter",
        "label",
        "pond",
    ]) else {
        return;
    };

    // The raw triangle: a frame per requestAnimationFrame, the triangle over the clear colour.
    let page = run(&modules[0], 10);
    let canvases: Vec<String> =
        crate::renderer::gpu::video::sources_of_scope(page.renderer.videos.scope())
            .into_iter()
            .filter_map(|(key, canvas)| canvas.then_some(key))
            .collect();
    assert_eq!(
        canvases,
        crate::webgpu::ring::keys_of(page.renderer.videos.scope())
            .into_iter()
            .filter(|key| !key.ends_with(":-1"))
            .collect::<Vec<_>>(),
        "the canvas plays its ring as a typed canvas source"
    );
    let (size, centre, corner) = shown(&page).expect("the triangle's frames reach the compositor");
    assert!(
        size[0] == size[1] && size[0] > 0 && size[0] % 2 == 0,
        "a square box at scale 2: {size:?}"
    );
    // GPUs round the clear colour's sRGB encoding a unit apart.
    assert!(
        corner[..3]
            .iter()
            .zip([26u8, 20, 20])
            .all(|(got, want)| got.abs_diff(want) <= 1),
        "the clear colour at a corner, within 1 for GPU rounding: {corner:?}"
    );
    assert!(
        centre != corner && centre[3] == 255,
        "the triangle at the centre: {centre:?}"
    );

    // The three.js triangle, plain and with MSAA: the background, the triangle over it.
    for module in &modules[1..3] {
        let page = run(module, 10);
        let (size, centre, corner) = shown(&page).expect("three's frames reach the compositor");
        assert!(size[0] == size[1] && size[0] > 0, "{size:?}");
        let near = |a: u8, b: u8| a.abs_diff(b) <= 3;
        assert!(
            near(corner[0], 0x1a) && near(corner[1], 0x14) && near(corner[2], 0x14),
            "three's background at a corner: {corner:?}"
        );
        assert!(
            centre != corner && centre[3] == 255,
            "the triangle at the centre: {centre:?}"
        );
    }

    // The starter: the package PNG decoded to an ImageBitmap, uploaded, closed, and drawn lit on
    // the crate at the centre over the background.
    let page = run(&modules[4], 10);
    let (_, centre, corner) = shown(&page).expect("the starter's frames reach the compositor");
    let near = |a: u8, b: u8| a.abs_diff(b) <= 3;
    assert!(
        near(corner[0], 0x1a) && near(corner[1], 0x14) && near(corner[2], 0x14),
        "the background at a corner: {corner:?}"
    );
    let [b, g, r, a] = centre;
    assert!(
        a == 255 && r > g && g > b && r - b > 40,
        "the crate's wood at the centre (BGRA): {centre:?}"
    );
    assert_eq!(
        page.image_bitmap_bytes(),
        0,
        "the bitmap closed after upload"
    );

    // The bench page runs its frames: each crosses the synthetic scene's 4005 calls.
    let mut page = open(&modules[3]);
    let ran = frames(&mut page, &mut 0, 300, |page| {
        eval(page, "String(__lingxiaGpuLastCommands())") == "4005"
    });
    assert!(ran < 300, "the bench ran no frame in 300");
    assert_eq!(page.webgpu_devices(), 1, "the bench's device is live");
    let calls = eval(&page, "String(__lingxiaGpuLastCommands())");
    assert_eq!(calls, "4005", "a bench frame crossed");

    // The label page: a 2D OffscreenCanvas drawn with text and uploaded via three's CanvasTexture
    // onto a plane over the dark background.
    let page = run(&modules[5], 10);
    let (_, centre, corner) = shown(&page).expect("the label's frames reach the compositor");
    assert!(
        near(corner[0], 0x1a) && near(corner[1], 0x14) && near(corner[2], 0x14),
        "the label scene background at a corner: {corner:?}"
    );
    let [b, _g, _r, a] = centre;
    assert!(
        a == 255 && b > 150,
        "the CanvasTexture label plane at the centre (BGRA, blue or white glyph): {centre:?}"
    );

    // The Pond page: PixiJS 8.23 WebGPU draws koi, lily pads, and a Pixi Text label over water.
    let page = run(&modules[6], 10);
    let (w, h, rgba) = shown_rgba(&page).expect("Pond's frames reach the compositor");
    assert!(w > 0 && h > 0, "Pond produced a non-empty frame: {w}x{h}");
    let non_water = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| {
            px[0].abs_diff(0x0e) > 10 || px[1].abs_diff(0x3a) > 10 || px[2].abs_diff(0x4a) > 10
        })
        .count();
    assert!(
        non_water > 500,
        "Pond drew fish, pads, and text over the water ({non_water} non-water pixels)"
    );
}

#[test]
fn pond_draws_fish_and_text_and_responds_to_pointer() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    let Some(modules) = built(&["pond"]) else {
        return;
    };
    let mut page = open(&modules[0]);
    let mut at = 0u64;
    let step =
        |page: &mut ViewSession, at: &mut u64, most: u64, stop: &dyn Fn(&ViewSession) -> bool| {
            for _ in 0..most {
                let now = Duration::from_millis(16 * *at);
                *at += 1;
                page.prepare_view_animated(640, 960, 2.0, true, None, now, Ok)
                    .unwrap();
                page.report_frame_events().unwrap();
                while page.take_yield() {
                    page.run_yields().unwrap();
                }
                serve(page);
                page.run_standard_timers().unwrap();
                page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
                if stop(page) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        };
    step(&mut page, &mut at, 600, &has_frame);
    step(&mut page, &mut at, 15, &|_| false);

    let (w, h, rgba) = shown_rgba(&page).expect("Pond produced a frame");
    assert_eq!((w, h), (640, 960));

    // Save macOS Metal screenshot for inspection.
    if let Some(home) = std::env::var_os("HOME") {
        let dir = std::path::PathBuf::from(home).join("github/.lingxia-lanes/agy");
        if dir.is_dir() {
            let mut png = Vec::new();
            image::ImageEncoder::write_image(
                image::codecs::png::PngEncoder::new(&mut png),
                &rgba,
                w,
                h,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
            let _ = std::fs::write(dir.join("pond-mac.png"), png);
        }
    }

    // Check water background colour at top-left corner (#0e3a4a).
    let corner = &rgba[0..4];
    assert!(
        corner[0].abs_diff(0x0e) <= 3
            && corner[1].abs_diff(0x3a) <= 3
            && corner[2].abs_diff(0x4a) <= 3
            && corner[3] == 255,
        "water background at corner: {corner:?}"
    );

    // Check Pixi Text label ("POND 0") rendered bright white glyphs in the top band (y 16..100 px).
    let mut text_white = 0usize;
    for y in 16..100u32 {
        for x in 160..480u32 {
            let i = ((y * w + x) * 4) as usize;
            if rgba[i] > 180 && rgba[i + 1] > 180 && rgba[i + 2] > 180 {
                text_white += 1;
            }
        }
    }
    assert!(
        text_white > 40,
        "Pixi Text label rendered white glyphs in the top band ({text_white} px)"
    );

    // Check pond area has warm koi pixels (r > b + 40) and green lily-pad pixels.
    let mut koi_pixels = 0usize;
    let mut pad_pixels = 0usize;
    for y in 120..900u32 {
        for x in 20..620u32 {
            let i = ((y * w + x) * 4) as usize;
            let [r, g, b, _] = [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
            if r > b.saturating_add(40) && r > 120 {
                koi_pixels += 1;
            }
            if g > r.saturating_add(20) && g > b.saturating_add(10) {
                pad_pixels += 1;
            }
        }
    }
    assert!(koi_pixels > 200, "Pond drew koi sprites ({koi_pixels} px)");
    assert!(pad_pixels > 500, "Pond drew lily pads ({pad_pixels} px)");

    // Pointer test: tap open water and tap a koi via onPointer -> Pixi EventBoundary.hitTest.
    let (handle, identity) = page
        .retained
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find_map(|node| {
            (node.test_id == "pond")
                .then(|| {
                    node.on_pointer_event
                        .map(|(h, _)| (h, node.identity.clone()))
                })
                .flatten()
        })
        .expect("pond canvas has onPointer handler");
    let tap = |page: &mut ViewSession, x: f64, y: f64| {
        let payload = serde_json::json!({
            "phase": "down",
            "pointerId": 1,
            "pointer": "touch",
            "button": "primary",
            "x": x,
            "y": y,
            "width": 320,
            "height": 480,
            "timeStamp": 100
        })
        .to_string();
        page.input_report(
            crate::session::InputKind::Pointer,
            page.generation(),
            handle,
            &identity,
            &payload,
        )
        .unwrap();
    };
    // Tap open water first (drops food).
    tap(&mut page, 160.0, 140.0);
    // Tap directly on koi #0 near centre (0.50 * 320, 0.55 * 480) to hit-test its Sprite.
    tap(&mut page, 160.0, 264.0);
    step(&mut page, &mut at, 10, &|_| false);

    let status = page
        .retained
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|n| n.test_id == "pond-status")
        .map(|n| n.text.clone())
        .unwrap();
    assert!(
        status.contains("2 taps"),
        "both taps reached PondView.tap via EventBoundary: {status:?}"
    );
}

/// The sequence of the newest frame on the page's one WebGPU canvas, 0 with none.
fn newest_frame(page: &ViewSession) -> u64 {
    let published = crate::webgpu::adapter::publish_for_tests().unwrap();
    let (ui, _) =
        pollster::block_on(published.adapter.request_device(&Default::default())).unwrap();
    crate::webgpu::ring::keys_of(page.renderer.videos.scope())
        .iter()
        .filter(|key| !key.ends_with(":-1"))
        .filter_map(|key| crate::webgpu::ring::existing(key))
        .filter_map(|ring| ring.take(&ui, 0).ok().flatten())
        .map(|(_, seq)| seq)
        .max()
        .unwrap_or(0)
}

/// three and Pixi each lose their device (`lxdev page lose-device`) while their frame loop runs:
/// the frames until the disposer draw into the lost device without a throw, and the replacement
/// `onContext` draws on a new device.
#[test]
fn three_and_pixi_pages_lose_their_device_and_regain_it() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    let Some(modules) = built(&["three", "pond"]) else {
        return;
    };
    for (name, module) in ["three", "pond"].iter().zip(&modules) {
        let mut page = open(module);
        // A throw in a frame fails the page, as under `lingxia dev`.
        page.loud = true;
        let mut at = 0;
        frames(&mut page, &mut at, 600, has_frame);
        frames(&mut page, &mut at, 5, |_| false);
        let before = newest_frame(&page);
        // Every live device is lost: Pixi's support check also holds one, which it does not reopen.
        let devices = page.webgpu_devices();
        let answer = page.lose_gpu_canvases(None).unwrap();
        assert_eq!(
            answer,
            serde_json::json!({ "devices": devices, "canvases": [name] }),
            "{name}"
        );
        let ran = frames(&mut page, &mut at, 600, |page| {
            page.webgpu_devices() > 0 && newest_frame(page) > before
        });
        assert!(ran < 600, "{name}: the replacement drew no frame");
        frames(&mut page, &mut at, 5, |_| false);
        page.take_handler_failure()
            .unwrap_or_else(|failure| panic!("{name}: {failure}"));
        assert_eq!(page.webgpu_devices(), 1, "{name}: the replacement's device");
    }
}
