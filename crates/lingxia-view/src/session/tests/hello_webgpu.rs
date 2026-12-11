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
    let out = std::env::temp_dir().join(format!("lingxia-hello-webgpu-{}", std::process::id()));
    let list: Vec<String> = pages
        .iter()
        .map(|page| format!("pages/{page}/index.tsx"))
        .collect();
    let script = format!(
        "const {{ buildPages }} = await import('{ROOT}/packages/lingxia-view/compiler/index.mjs'); \
         await buildPages({:?}, {list:?}, {:?}, {{}}, {{ dev: true, chunks: false, messages: null, inputsRecord: {:?} }});",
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
    for (id, path) in page.take_fetches() {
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

/// The newest frame of the page's one WebGPU canvas, as the compositor takes it: its size and its
/// centre and corner pixels (BGRA).
fn shown(page: &ViewSession) -> Result<([u32; 2], [u8; 4], [u8; 4]), String> {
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
}
