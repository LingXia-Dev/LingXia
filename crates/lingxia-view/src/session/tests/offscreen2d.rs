//! 2D `OffscreenCanvas` tests: CPU rasterization (rect, path, text, put/getImageData), flush
//! order and persistent state, bitmap budget accounting, PNG/JPEG encoding, and macOS Metal
//! WebGPU texture upload + sampling.
use super::*;

fn eval_str(page: &ViewSession, code: &str) -> String {
    page.execute(|| {
        page.context
            .eval::<String>(rong::Source::from_bytes(code))
            .map_err(|e| crate::engine::js_error(&page.context, e))
    })
    .unwrap()
}

const EMPTY_PAGE: &str = "function render(){return h('page',{})} ";

#[test]
fn offscreen2d_raster_rect_path_text_and_image_data() {
    let mut page = ViewSession::new(&source(EMPTY_PAGE)).unwrap();
    page.register_font("Wide", include_bytes!("wide.ttf").to_vec())
        .unwrap();

    // 1. fillRect colour + path fill + text + getImageData/putImageData round-trip.
    let result = eval_str(
        &page,
        r#"(function(){
            const c = new OffscreenCanvas(64, 32);
            const ctx = c.getContext('2d');
            // Background rect: red (#e02040).
            ctx.fillStyle = '#e02040';
            ctx.fillRect(0, 0, 64, 32);

            // Green triangle path on the left half.
            ctx.fillStyle = '#00ff00';
            ctx.beginPath();
            ctx.moveTo(4, 4);
            ctx.lineTo(28, 4);
            ctx.lineTo(16, 28);
            ctx.closePath();
            ctx.fill();

            // White text on the right half using the registered font.
            ctx.fillStyle = '#ffffff';
            ctx.font = '20px Wide, sans-serif';
            ctx.fillText('A', 36, 24);

            const bg = Array.from(ctx.getImageData(1, 1, 1, 1).data);
            const tri = Array.from(ctx.getImageData(16, 12, 1, 1).data);
            const textRegion = ctx.getImageData(32, 0, 32, 32).data;
            let whitePixels = 0;
            for (let i = 0; i < textRegion.length; i += 4) {
                if (textRegion[i] > 200 && textRegion[i+1] > 200 && textRegion[i+2] > 200) whitePixels++;
            }

            // putImageData + getImageData exact round-trip on opaque pixels.
            const put = ctx.createImageData(2, 2);
            put.data.set([
                10, 20, 30, 255,   40, 50, 60, 255,
                70, 80, 90, 255,  100, 110, 120, 255,
            ]);
            ctx.putImageData(put, 2, 2);
            const got = Array.from(ctx.getImageData(2, 2, 2, 2).data);

            // Out-of-bounds getImageData reads transparent black.
            const oob = Array.from(ctx.getImageData(-1, -1, 1, 1).data);

            // alpha: false starts opaque black and keeps alpha = 255.
            const opaque = new OffscreenCanvas(4, 4);
            const octx = opaque.getContext('2d', { alpha: false });
            const opx = Array.from(octx.getImageData(0, 0, 1, 1).data);

            // Setting width resets the bitmap to transparent black.
            c.width = 16;
            const afterResize = Array.from(ctx.getImageData(0, 0, 1, 1).data);

            return JSON.stringify({ bg, tri, whitePixels, got, oob, opx, afterResize });
        })()"#,
    );
    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(parsed["bg"], serde_json::json!([0xe0, 0x20, 0x40, 255]));
    assert_eq!(parsed["tri"], serde_json::json!([0, 255, 0, 255]));
    assert!(
        parsed["whitePixels"].as_u64().unwrap() > 10,
        "text rendered visible white glyphs: {parsed}"
    );
    assert_eq!(
        parsed["got"],
        serde_json::json!([
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255
        ])
    );
    assert_eq!(parsed["oob"], serde_json::json!([0, 0, 0, 0]));
    assert_eq!(parsed["opx"], serde_json::json!([0, 0, 0, 255]));
    assert_eq!(parsed["afterResize"], serde_json::json!([0, 0, 0, 0]));
}

#[test]
fn offscreen2d_flush_order_persistent_state_transfer_and_blob() {
    let page = ViewSession::new(&source(EMPTY_PAGE)).unwrap();

    // Task 1: draw red with translate + save, do NOT read back (flushes at task end).
    eval_str(
        &page,
        r#"(function(){
            globalThis.__c = new OffscreenCanvas(16, 16);
            globalThis.__ctx = __c.getContext('2d');
            __ctx.fillStyle = '#ff0000';
            __ctx.translate(4, 4);
            __ctx.save();
            __ctx.fillRect(0, 0, 4, 4);
            return 'ok';
        })()"#,
    );

    // Task 2: draw again relying on persisted fillStyle & translate, then restore, then read back.
    let result = eval_str(
        &page,
        r#"(function(){
            __ctx.fillRect(4, 0, 4, 4); // lands at (8..12, 4..8) because translate(4,4) persisted
            __ctx.restore();
            __ctx.fillStyle = '#0000ff';
            __ctx.fillRect(0, 4, 4, 4); // lands at (4..8, 8..12) because save was after translate(4,4)

            const p1 = Array.from(__ctx.getImageData(5, 5, 1, 1).data);
            const p2 = Array.from(__ctx.getImageData(9, 5, 1, 1).data);
            const p3 = Array.from(__ctx.getImageData(5, 9, 1, 1).data);

            // transferToImageBitmap returns bitmap and clears the canvas.
            const bmp = __c.transferToImageBitmap();
            const bmpSize = [bmp.width, bmp.height];
            const cleared = Array.from(__ctx.getImageData(5, 5, 1, 1).data);
            bmp.close();

            return JSON.stringify({ p1, p2, p3, bmpSize, cleared });
        })()"#,
    );
    let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(parsed["p1"], serde_json::json!([255, 0, 0, 255]));
    assert_eq!(parsed["p2"], serde_json::json!([255, 0, 0, 255]));
    assert_eq!(parsed["p3"], serde_json::json!([0, 0, 255, 255]));
    assert_eq!(parsed["bmpSize"], serde_json::json!([16, 16]));
    assert_eq!(parsed["cleared"], serde_json::json!([0, 0, 0, 0]));

    // convertToBlob produces valid PNG and JPEG bytes.
    eval_str(
        &page,
        r#"(function(){
            const c = new OffscreenCanvas(4, 4);
            const ctx = c.getContext('2d');
            ctx.fillStyle = '#123456';
            ctx.fillRect(0, 0, 4, 4);
            globalThis.__blobOut = null;
            Promise.all([
                c.convertToBlob().then(b => b.arrayBuffer().then(a => ({ type: b.type, bytes: Array.from(new Uint8Array(a)) }))),
                c.convertToBlob({ type: 'image/jpeg', quality: 0.9 }).then(b => b.arrayBuffer().then(a => ({ type: b.type, bytes: Array.from(new Uint8Array(a)) }))),
            ]).then(r => { globalThis.__blobOut = JSON.stringify(r); });
            return 'ok';
        })()"#,
    );
    let blobs_json = eval_str(&page, "globalThis.__blobOut || ''");
    let blobs: serde_json::Value = serde_json::from_str(&blobs_json).unwrap();
    assert_eq!(blobs[0]["type"], "image/png");
    let png_bytes: Vec<u8> = blobs[0]["bytes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect();
    let (decoded_png, _) = crate::scene::bitmap::Bitmap::decode(&png_bytes).unwrap();
    assert_eq!((decoded_png.width, decoded_png.height), (4, 4));
    assert_eq!(&decoded_png.pixels[..4], &[0x12, 0x34, 0x56, 255]);

    assert_eq!(blobs[1]["type"], "image/jpeg");
    let jpg_bytes: Vec<u8> = blobs[1]["bytes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect();
    let (decoded_jpg, _) = crate::scene::bitmap::Bitmap::decode(&jpg_bytes).unwrap();
    assert_eq!((decoded_jpg.width, decoded_jpg.height), (4, 4));
}

#[test]
fn offscreen2d_budget_accounting_and_quota() {
    let page = ViewSession::new(&source(EMPTY_PAGE)).unwrap();
    assert_eq!(page.image_bitmap_bytes(), 0);

    eval_str(
        &page,
        r#"(function(){
            globalThis.__b1 = new OffscreenCanvas(100, 100);
            globalThis.__b1.getContext('2d');
            return 'ok';
        })()"#,
    );
    assert_eq!(page.image_bitmap_bytes(), 100 * 100 * 4);

    // Resize updates accounted bytes.
    eval_str(&page, "__b1.width = 200; 'ok'");
    assert_eq!(page.image_bitmap_bytes(), 200 * 100 * 4);

    // transferToImageBitmap moves bytes to ImageBitmap without double-counting; close() frees them.
    eval_str(
        &page,
        "globalThis.__bmp = __b1.transferToImageBitmap(); 'ok'",
    );
    assert_eq!(page.image_bitmap_bytes(), 200 * 100 * 4);
    eval_str(&page, "__bmp.close(); 'ok'");
    assert_eq!(page.image_bitmap_bytes(), 0);

    // Pushing past the 256 MiB page budget throws QuotaExceededError.
    let err = eval_str(
        &page,
        r#"(function(){
            const held = [];
            try {
                // Each 3000x3000 canvas is 36 MB; 8 of them is 288 MB > 256 MiB.
                for (let i = 0; i < 8; i++) {
                    const c = new OffscreenCanvas(3000, 3000);
                    c.getContext('2d');
                    held.push(c);
                }
                return 'none';
            } catch (e) {
                return e.name;
            }
        })()"#,
    );
    assert_eq!(err, "QuotaExceededError");
}

/// macOS Metal pixel test: draws text and a rect into a 2D OffscreenCanvas, uploads it to a WebGPU
/// texture with `copyExternalImageToTexture`, samples it in a render pass, and verifies the pixels
/// (plus snapshot isolation when the canvas is overwritten after upload).
#[cfg(all(feature = "gpu", target_os = "macos"))]
#[test]
fn offscreen2d_webgpu_texture_upload_and_sample_pixels() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    let mut page = ViewSession::new(&source(EMPTY_PAGE)).unwrap();
    page.register_font("Wide", include_bytes!("wide.ttf").to_vec())
        .unwrap();

    eval_str(
        &page,
        r#"(async function(){
            const gpu = __lingxiaWebGPUTest.gpu;
            const adapter = await gpu.requestAdapter();
            const device = await adapter.requestDevice();

            const W = 64, H = 32;
            const c = new OffscreenCanvas(W, H);
            const ctx = c.getContext('2d');
            ctx.fillStyle = '#0040ff';
            ctx.fillRect(0, 0, W, H);
            ctx.fillStyle = '#ffffff';
            ctx.font = '24px Wide, sans-serif';
            ctx.fillText('HI', 8, 24);

            const srcTex = device.createTexture({
                size: [W, H],
                format: 'rgba8unorm',
                usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST | GPUTextureUsage.RENDER_ATTACHMENT,
            });
            device.queue.copyExternalImageToTexture({ source: c }, { texture: srcTex }, [W, H]);

            // Overwrite the OffscreenCanvas with green AFTER upload to verify snapshot semantics.
            ctx.fillStyle = '#00ff00';
            ctx.fillRect(0, 0, W, H);

            const dstTex = device.createTexture({
                size: [W, H],
                format: 'rgba8unorm',
                usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC,
            });
            const shader = device.createShaderModule({ code: `
                @group(0) @binding(0) var s: sampler;
                @group(0) @binding(1) var t: texture_2d<f32>;
                struct VSOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
                @vertex fn vs(@builtin(vertex_index) i: u32) -> VSOut {
                    var p = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
                    var out: VSOut;
                    out.pos = vec4f(p[i], 0.0, 1.0);
                    out.uv = vec2f((p[i].x + 1.0) * 0.5, (1.0 - p[i].y) * 0.5);
                    return out;
                }
                @fragment fn fs(in: VSOut) -> @location(0) vec4f {
                    return textureSample(t, s, in.uv);
                }
            ` });
            const pipeline = device.createRenderPipeline({
                layout: 'auto',
                vertex: { module: shader, entryPoint: 'vs' },
                fragment: { module: shader, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] },
            });
            const bindGroup = device.createBindGroup({
                layout: pipeline.getBindGroupLayout(0),
                entries: [
                    { binding: 0, resource: device.createSampler({ magFilter: 'nearest', minFilter: 'nearest' }) },
                    { binding: 1, resource: srcTex.createView() },
                ],
            });
            const enc = device.createCommandEncoder();
            const pass = enc.beginRenderPass({
                colorAttachments: [{ view: dstTex.createView(), loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }],
            });
            pass.setPipeline(pipeline);
            pass.setBindGroup(0, bindGroup);
            pass.draw(3);
            pass.end();

            const bytesPerRow = 256;
            const readback = device.createBuffer({
                size: bytesPerRow * H,
                usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ,
            });
            enc.copyTextureToBuffer({ texture: dstTex }, { buffer: readback, bytesPerRow }, [W, H]);
            device.queue.submit([enc.finish()]);
            await readback.mapAsync(GPUMapMode.READ);
            const data = new Uint8Array(readback.getMappedRange());
            const corner = [data[0], data[1], data[2], data[3]];
            let whitePixels = 0;
            for (let y = 0; y < H; y++) {
                for (let x = 0; x < W; x++) {
                    const i = y * bytesPerRow + x * 4;
                    if (data[i] > 200 && data[i+1] > 200 && data[i+2] > 200) whitePixels++;
                }
            }
            readback.unmap();
            device.destroy();
            globalThis.__gpuResult = JSON.stringify({ corner, whitePixels });
        })().catch(e => { globalThis.__gpuResult = 'ERR:' + e.message; }); 'started'"#,
    );

    let mut out = String::new();
    for _ in 0..200 {
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        out = eval_str(&page, "globalThis.__gpuResult || ''");
        if !out.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        !out.is_empty() && !out.starts_with("ERR:"),
        "WebGPU pixel test failed: {out}"
    );
    let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
    let corner = parsed["corner"].as_array().unwrap();
    assert_eq!(corner[0].as_u64().unwrap(), 0, "red channel: {corner:?}");
    assert!(
        corner[1].as_u64().unwrap().abs_diff(0x40) <= 2,
        "green channel (not overwritten by later green draw): {corner:?}"
    );
    assert_eq!(corner[2].as_u64().unwrap(), 255, "blue channel: {corner:?}");
    assert_eq!(
        corner[3].as_u64().unwrap(),
        255,
        "alpha channel: {corner:?}"
    );
    assert!(
        parsed["whitePixels"].as_u64().unwrap() > 20,
        "sampled white text glyphs from OffscreenCanvas texture: {parsed}"
    );
}
