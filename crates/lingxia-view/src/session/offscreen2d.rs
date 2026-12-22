//! 2D `OffscreenCanvas`: CPU rasterization via `vello_cpu` into straight-alpha RGBA8 backing
//! stores held in the page's `Bitmaps` store (counted in `imageBitmapBytes` and against the
//! 256 MiB page budget). Draws record in JS and flush once per task or before pixel reads.
use crate::engine::{JSArrayBuffer, JSContext, JSFunc, JSValue};
use crate::protocol::limits;
use crate::scene::bitmap::{self, Bitmap, Bitmaps};
use crate::scene::canvas::{Drawing, FontBase, Stream};
use rong::IntoJSValue;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

struct Entry {
    width: u32,
    height: u32,
    alpha: bool,
    bitmap_id: Option<u32>,
}

#[derive(Default)]
struct Registry {
    entries: HashMap<u32, Entry>,
    next: u32,
}

fn blank_pixels(width: u32, height: u32, alpha: bool) -> Vec<u8> {
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    if !alpha {
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    pixels
}

fn error_json(error: String) -> String {
    let (name, message) = error
        .split_once(": ")
        .filter(|(name, _)| name.ends_with("Error"))
        .unwrap_or(("InvalidStateError", error.as_str()));
    serde_json::json!({ "error": name, "message": message }).to_string()
}

fn ok_or_error(result: Result<serde_json::Value, String>) -> String {
    match result {
        Ok(value) => value.to_string(),
        Err(error) => error_json(error),
    }
}

fn allocate_blank(store: &Bitmaps, width: u32, height: u32, alpha: bool) -> Result<u32, String> {
    bitmap::check(width, height)?;
    let bmp = Bitmap {
        width,
        height,
        pixels: blank_pixels(width, height, alpha),
    };
    store.lock().unwrap_or_else(|p| p.into_inner()).insert(bmp)
}

/// A snapshotted canvas waiting to be PNG/JPEG encoded off the JS thread.
pub(crate) struct EncodeJob {
    pub job: u32,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    mime: String,
    quality: f64,
}

impl EncodeJob {
    /// Encodes the snapshotted straight-RGBA8 pixels; call off the View worker.
    pub(crate) fn run(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        if self.mime == "image/jpeg" {
            let rgb: Vec<u8> = self
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let a = u16::from(p[3]);
                    [
                        ((u16::from(p[0]) * a + 127) / 255) as u8,
                        ((u16::from(p[1]) * a + 127) / 255) as u8,
                        ((u16::from(p[2]) * a + 127) / 255) as u8,
                    ]
                })
                .collect();
            image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut out,
                (self.quality * 100.0).round().clamp(1.0, 100.0) as u8,
            )
            .encode(
                &rgb,
                self.width,
                self.height,
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|e| format!("convertToBlob: {e}"))?;
        } else {
            image::ImageEncoder::write_image(
                image::codecs::png::PngEncoder::new(&mut out),
                &self.pixels,
                self.width,
                self.height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| format!("convertToBlob: {e}"))?;
        }
        Ok(out)
    }
}

#[derive(Default)]
pub(super) struct PendingEncodes {
    wanted: Vec<EncodeJob>,
    next: u32,
}

pub(super) type SharedEncodes = Rc<RefCell<PendingEncodes>>;

pub(super) fn install(
    context: &JSContext,
    store: &Bitmaps,
    measure: &super::canvas::Measure,
    encodes: &SharedEncodes,
) -> Result<(), String> {
    let registry = Rc::new(RefCell::new(Registry::default()));
    let global = context.global();
    let set = |name: &str, function: Result<JSFunc, rong::RongJSError>| {
        global
            .set(name, function.map_err(|e| e.to_string())?)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    set(
        "__lingxiaOffscreen2dCreate",
        JSFunc::new(
            context,
            move |width: f64, height: f64, alpha: bool| -> String {
                ok_or_error((|| {
                    let (w, h) = (width as u32, height as u32);
                    let bitmap_id = if w > 0 && h > 0 {
                        Some(allocate_blank(&bitmaps, w, h, alpha)?)
                    } else {
                        None
                    };
                    let mut reg = reg.borrow_mut();
                    reg.next += 1;
                    let id = reg.next;
                    reg.entries.insert(
                        id,
                        Entry {
                            width: w,
                            height: h,
                            alpha,
                            bitmap_id,
                        },
                    );
                    Ok(serde_json::json!({ "id": id }))
                })())
            },
        ),
    )?;

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    set(
        "__lingxiaOffscreen2dResize",
        JSFunc::new(context, move |id: f64, width: f64, height: f64| -> String {
            ok_or_error((|| {
                let (w, h) = (width as u32, height as u32);
                let mut reg = reg.borrow_mut();
                let Some(entry) = reg.entries.get_mut(&(id as u32)) else {
                    return Ok(serde_json::json!({}));
                };
                if w > 0 && h > 0 {
                    bitmap::check(w, h)?;
                    let bmp = Bitmap {
                        width: w,
                        height: h,
                        pixels: blank_pixels(w, h, entry.alpha),
                    };
                    let mut store = bitmaps.lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(bid) = entry.bitmap_id {
                        store.replace(bid, bmp)?;
                    } else {
                        entry.bitmap_id = Some(store.insert(bmp)?);
                    }
                } else if let Some(bid) = entry.bitmap_id.take() {
                    bitmaps.lock().unwrap_or_else(|p| p.into_inner()).close(bid);
                }
                entry.width = w;
                entry.height = h;
                Ok(serde_json::json!({}))
            })())
        }),
    )?;

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    let shaper = Arc::clone(measure);
    set(
        "__lingxiaOffscreen2dFlush",
        JSFunc::new(
            context,
            move |cx: JSContext,
                  id: f64,
                  ops: JSValue,
                  styles: JSValue,
                  texts: JSValue,
                  pixels: JSValue,
                  held: JSValue|
                  -> String {
                ok_or_error((|| {
                    // Taken first: a flush that draws nothing still ends the stream's holds.
                    let held = super::bitmaps::held(&super::canvas::numbers(held)?, &bitmaps);
                    let (w, h, alpha, existing_id) = {
                        let reg = reg.borrow();
                        let Some(entry) = reg.entries.get(&(id as u32)) else {
                            return Ok(serde_json::json!({}));
                        };
                        if entry.width == 0 || entry.height == 0 {
                            return Ok(serde_json::json!({}));
                        }
                        (entry.width, entry.height, entry.alpha, entry.bitmap_id)
                    };
                    let ops = super::canvas::numbers(ops)?;
                    if ops.is_empty() {
                        return Ok(serde_json::json!({}));
                    }
                    let styles = super::canvas::strings(styles, &cx, limits::CANVAS_STYLE_BYTES)?;
                    let texts = super::canvas::strings(texts, &cx, limits::CANVAS_TEXT_BYTES)?;
                    let pixels = super::canvas::pixel_buffers(pixels, &cx)?;
                    let existing = existing_id
                        .and_then(|bid| bitmaps.lock().unwrap_or_else(|p| p.into_inner()).get(bid));
                    // Seed the rasterizer with the existing backing store so each flush accumulates on top.
                    let base = if let Some(existing) = existing {
                        let scene_bmp = crate::scene::image::Bitmap::from_rgba(
                            w as u16,
                            h as u16,
                            &existing.pixels,
                        );
                        Drawing::flattened(scene_bmp, 1.0)
                    } else if !alpha {
                        let scene_bmp = crate::scene::image::Bitmap::from_rgba(
                            w as u16,
                            h as u16,
                            &blank_pixels(w, h, false),
                        );
                        Drawing::flattened(scene_bmp, 1.0)
                    } else {
                        Drawing::empty()
                    };
                    let stream = Stream {
                        ops: &ops,
                        names: &styles,
                        texts: &texts,
                        pixels: &pixels,
                        held: &held,
                    };
                    let drawing = {
                        let mut measurer = shaper.lock().unwrap_or_else(|p| p.into_inner());
                        base.decode(
                            &stream,
                            true,
                            FontBase {
                                em: 14.0,
                                rem: 16.0,
                            },
                            &mut *measurer,
                        )?
                    };
                    let inks = crate::scene::canvas::inks(&drawing, [0, 0, 0, 255], |v| {
                        Err(format!(
                            "TypeError: OffscreenCanvas takes CSS colors only, not theme token '{v}'"
                        ))
                    })?;
                    let images = HashMap::new();
                    let pixmap = crate::renderer::canvas_raster::rasterize_canvas(
                        &drawing,
                        &inks,
                        &images,
                        [f64::from(w), f64::from(h)],
                        1.0,
                    )?;
                    let mut rgba = pixmap.take_rgba8(peniko::ImageAlphaType::Alpha);
                    if !alpha {
                        for px in rgba.as_chunks_mut::<4>().0 {
                            px[3] = 255;
                        }
                    }
                    let bmp = Bitmap {
                        width: w,
                        height: h,
                        pixels: rgba,
                    };
                    let mut reg = reg.borrow_mut();
                    if let Some(entry) = reg.entries.get_mut(&(id as u32)) {
                        let mut store = bitmaps.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(bid) = entry.bitmap_id {
                            store.replace(bid, bmp)?;
                        } else {
                            entry.bitmap_id = Some(store.insert(bmp)?);
                        }
                    }
                    Ok(serde_json::json!({}))
                })())
            },
        ),
    )?;

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    set(
        "__lingxiaOffscreen2dGetImageData",
        JSFunc::new(
            context,
            move |cx: JSContext,
                  id: f64,
                  sx: f64,
                  sy: f64,
                  sw: f64,
                  sh: f64|
                  -> rong::JSResult<JSValue> {
                let (sx, sy, sw, sh) = (sx as i64, sy as i64, sw as u32, sh as u32);
                let mut out = vec![0u8; sw as usize * sh as usize * 4];
                let entry_info = reg
                    .borrow()
                    .entries
                    .get(&(id as u32))
                    .map(|e| (e.width, e.height, e.alpha, e.bitmap_id));
                if let Some((w, h, alpha, bid)) = entry_info
                    && w > 0
                    && h > 0
                {
                    let existing = bid
                        .and_then(|bid| bitmaps.lock().unwrap_or_else(|p| p.into_inner()).get(bid));
                    for row in 0..sh {
                        let src_y = sy + i64::from(row);
                        if src_y < 0 || src_y >= i64::from(h) {
                            continue;
                        }
                        let x0 = sx.max(0);
                        let x1 = (sx + i64::from(sw)).min(i64::from(w));
                        if x0 >= x1 {
                            continue;
                        }
                        let dst_start = (row as usize * sw as usize + (x0 - sx) as usize) * 4;
                        let count = (x1 - x0) as usize * 4;
                        if let Some(ref bmp) = existing {
                            let src_start = (src_y as usize * w as usize + x0 as usize) * 4;
                            out[dst_start..dst_start + count]
                                .copy_from_slice(&bmp.pixels[src_start..src_start + count]);
                        } else if !alpha {
                            for px in out[dst_start..dst_start + count].as_chunks_mut::<4>().0 {
                                px[3] = 255;
                            }
                        }
                    }
                }
                Ok(JSArrayBuffer::from_bytes_owned(&cx, out)?.into_js_value(&cx))
            },
        ),
    )?;

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    set(
        "__lingxiaOffscreen2dTransfer",
        JSFunc::new(context, move |id: f64| -> String {
            ok_or_error((|| {
                let mut reg = reg.borrow_mut();
                let Some(entry) = reg.entries.get_mut(&(id as u32)) else {
                    return Err("InvalidStateError: the OffscreenCanvas has no context".into());
                };
                if entry.width == 0 || entry.height == 0 {
                    return Err("InvalidStateError: the OffscreenCanvas has no pixels".into());
                }
                let (new_id, width, height) = if let Some(bid) = entry.bitmap_id.take() {
                    bitmaps
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .transfer(bid)
                        .ok_or_else(|| "InvalidStateError: the backing store is gone".to_owned())?
                } else {
                    let new_id = allocate_blank(&bitmaps, entry.width, entry.height, entry.alpha)?;
                    (new_id, entry.width, entry.height)
                };
                Ok(serde_json::json!({ "id": new_id, "width": width, "height": height }))
            })())
        }),
    )?;

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    set(
        "__lingxiaOffscreen2dBitmap",
        JSFunc::new(context, move |id: f64| -> f64 {
            let mut reg = reg.borrow_mut();
            let Some(entry) = reg.entries.get_mut(&(id as u32)) else {
                return 0.0;
            };
            if let Some(bid) = entry.bitmap_id {
                return f64::from(bid);
            }
            if !entry.alpha
                && entry.width > 0
                && entry.height > 0
                && let Ok(bid) = allocate_blank(&bitmaps, entry.width, entry.height, false)
            {
                entry.bitmap_id = Some(bid);
                return f64::from(bid);
            }
            0.0
        }),
    )?;

    // Snapshots pixels synchronously at the call, then queues encoding off the JS thread.
    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    let pending_encodes = Rc::clone(encodes);
    set(
        "__lingxiaOffscreen2dEncode",
        JSFunc::new(
            context,
            move |id: f64, width: f64, height: f64, mime: String, quality: f64| -> String {
                ok_or_error((|| {
                    let (w, h, pixels) = if id > 0.0 {
                        let info = reg
                            .borrow()
                            .entries
                            .get(&(id as u32))
                            .map(|e| (e.width, e.height, e.alpha, e.bitmap_id))
                            .ok_or_else(|| "the OffscreenCanvas is gone".to_owned())?;
                        let existing = info.3.and_then(|bid| {
                            bitmaps.lock().unwrap_or_else(|p| p.into_inner()).get(bid)
                        });
                        let rgba = existing.map_or_else(
                            || blank_pixels(info.0, info.1, info.2),
                            |bmp| bmp.pixels.clone(),
                        );
                        (info.0, info.1, rgba)
                    } else {
                        let (w, h) = (width as u32, height as u32);
                        bitmap::check(w, h)?;
                        (w, h, blank_pixels(w, h, true))
                    };
                    let mut pending = pending_encodes.borrow_mut();
                    pending.next += 1;
                    let job = pending.next;
                    pending.wanted.push(EncodeJob {
                        job,
                        width: w,
                        height: h,
                        pixels,
                        mime,
                        quality,
                    });
                    Ok(serde_json::json!({ "job": job }))
                })())
            },
        ),
    )?;

    let reg = Rc::clone(&registry);
    let bitmaps = Arc::clone(store);
    set(
        "__lingxiaOffscreen2dClose",
        JSFunc::new(context, move |id: f64| {
            if let Some(entry) = reg.borrow_mut().entries.remove(&(id as u32))
                && let Some(bid) = entry.bitmap_id
            {
                bitmaps.lock().unwrap_or_else(|p| p.into_inner()).close(bid);
            }
        }),
    )?;

    Ok(())
}

impl super::ViewSession {
    /// After a page task: any 2D `OffscreenCanvas` that recorded ops flushes to native now.
    pub(super) fn offscreen2d_task_end(&self) -> Result<(), String> {
        if !self.words.take(crate::engine::words::OFFSCREEN_2D) {
            return Ok(());
        }
        use crate::engine::Hook as _;
        self.context
            .hook::<()>("__lingxiaOffscreen2dTaskEnd")
            .map_err(|e| crate::engine::js_error(&self.context, e))
    }

    /// Snapshotted 2D OffscreenCanvases waiting to be encoded off the JS thread.
    pub(crate) fn take_offscreen2d_encodes(&self) -> Vec<EncodeJob> {
        std::mem::take(&mut self.offscreen2d_encodes.borrow_mut().wanted)
    }

    /// Delivers the finished `convertToBlob` bytes (or error) back to the page as a task of it.
    pub(crate) fn offscreen2d_encoded(
        &mut self,
        job: u32,
        encoded: Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        self.execute(|| {
            let func: JSFunc = self
                .context
                .global()
                .get("__lingxiaOffscreen2dEncoded")
                .map_err(|e| crate::engine::js_error(&self.context, e))?;
            let payload = match encoded {
                Ok(bytes) => JSArrayBuffer::from_bytes_owned(&self.context, bytes)
                    .map_err(|e| crate::engine::js_error(&self.context, e))?
                    .into_js_value(&self.context),
                Err(message) => message.into_js_value(&self.context),
            };
            func.call::<_, ()>(None, (f64::from(job), payload))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }
}
