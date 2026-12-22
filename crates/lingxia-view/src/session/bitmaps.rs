//! The natives behind `createImageBitmap`: a page's bitmaps live here, never in JS. Blobs decode
//! on a thread the host starts and come back as a task of the page; `ImageData` and bitmap
//! sources copy at the call. The page's bitmaps share one budget, freed with the page.
use crate::engine::{JSContext, JSFunc, JSTypedArray, JSValue};
pub(crate) use crate::scene::bitmap::Bitmaps;
use crate::scene::bitmap::{self, Bitmap, Shape};
use crate::scene::image::ImageError;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// A blob the page asked to decode, for the host to start.
pub(crate) struct Decode {
    pub job: u32,
    pub bytes: Vec<u8>,
    pub(crate) shape: Shape,
}

impl Decode {
    /// Decodes and shapes; call off the View worker.
    pub(crate) fn run(&self) -> Result<DecodedBitmap, String> {
        let (decoded, profiled) = Bitmap::decode(&self.bytes).map_err(|e: ImageError| e.message)?;
        if profiled && cfg!(any(test, feature = "dev")) {
            log::warn!(target: "lingxia_view", "VIEW_IMAGE: an image carries a colour profile other than sRGB; ImageBitmaps keep the encoded values (colorSpaceConversion 'none')");
        }
        let shaped = if self.shape == Shape::default() {
            decoded
        } else {
            decoded.shaped(&self.shape)?
        };
        Ok(DecodedBitmap(shaped))
    }
}

/// A decoded bitmap on its way back to its page.
pub(crate) struct DecodedBitmap(Bitmap);

#[derive(Default)]
pub(super) struct Pending {
    wanted: Vec<Decode>,
    next: u32,
}

pub(super) type Shared = Rc<RefCell<Pending>>;

fn answer(made: Result<(u32, u32, u32), String>) -> String {
    match made {
        Ok((id, width, height)) => {
            serde_json::json!({ "id": id, "width": width, "height": height }).to_string()
        }
        Err(error) => {
            let (name, message) = error
                .split_once(": ")
                .filter(|(name, _)| name.ends_with("Error"))
                .unwrap_or(("InvalidStateError", error.as_str()));
            serde_json::json!({ "error": name, "message": message }).to_string()
        }
    }
}

fn insert(store: &Bitmaps, bitmap: Bitmap) -> Result<(u32, u32, u32), String> {
    let (width, height) = (bitmap.width, bitmap.height);
    let id = store
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(bitmap)?;
    Ok((id, width, height))
}

pub(super) fn install(
    context: &JSContext,
    store: &Bitmaps,
    pending: &Shared,
) -> Result<(), String> {
    let global = context.global();
    let set = |name: &str, function: Result<JSFunc, rong::RongJSError>| {
        global
            .set(name, function.map_err(|e| e.to_string())?)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    let asked = Rc::clone(pending);
    set(
        "__lingxiaBitmapDecode",
        JSFunc::new(context, move |bytes: JSValue, shape: String| -> f64 {
            let Some(bytes) = bytes
                .into_object()
                .and_then(JSTypedArray::<u8>::from_object)
                .and_then(|view| view.byte_view().map(<[u8]>::to_vec))
            else {
                return 0.0;
            };
            let Ok(shape) = serde_json::from_str(&shape) else {
                return 0.0;
            };
            let mut pending = asked.borrow_mut();
            pending.next += 1;
            let job = pending.next;
            pending.wanted.push(Decode { job, bytes, shape });
            f64::from(job)
        }),
    )?;
    let made = Arc::clone(store);
    set(
        "__lingxiaBitmapMake",
        JSFunc::new(
            context,
            move |source: f64, pixels: JSValue, width: f64, height: f64, shape: String| -> String {
                let Ok(shape) = serde_json::from_str::<Shape>(&shape) else {
                    return answer(Err("TypeError: unreadable options".into()));
                };
                let bitmap = if source > 0.0 {
                    let from = made
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .get(source as u32);
                    match from {
                        Some(from) => from.shaped(&shape),
                        None => Err("InvalidStateError: the ImageBitmap is closed".into()),
                    }
                } else {
                    pixels
                        .into_object()
                        .and_then(JSTypedArray::<u8>::from_object)
                        .and_then(|view| view.byte_view().map(<[u8]>::to_vec))
                        .ok_or_else(|| "TypeError: the pixels cross as a Uint8Array".to_owned())
                        .and_then(|pixels| bitmap::from_pixels(width as u32, height as u32, pixels))
                        .and_then(|bitmap| {
                            if shape == Shape::default() {
                                Ok(bitmap)
                            } else {
                                bitmap.shaped(&shape)
                            }
                        })
                };
                answer(bitmap.and_then(|bitmap| insert(&made, bitmap)))
            },
        ),
    )?;
    let closing = Arc::clone(store);
    set(
        "__lingxiaBitmapClose",
        JSFunc::new(context, move |id: f64| {
            closing
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .close(id as u32);
        }),
    )?;
    let holding = Arc::clone(store);
    set(
        "__lingxiaBitmapHold",
        JSFunc::new(context, move |id: f64, pinned: bool| -> f64 {
            f64::from(
                holding
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .hold(id as u32, pinned),
            )
        }),
    )?;
    let again = Arc::clone(store);
    set(
        "__lingxiaBitmapHoldAgain",
        JSFunc::new(context, move |token: f64| -> f64 {
            f64::from(
                again
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .hold_again(token as u32),
            )
        }),
    )?;
    let releasing = Arc::clone(store);
    set(
        "__lingxiaBitmapRelease",
        JSFunc::new(context, move |token: f64| {
            releasing
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .release(token as u32);
        }),
    )?;
    Ok(())
}

/// The pixels a stream's held tokens name, each taken from `store`; a stale one paints nothing.
pub(super) fn held(tokens: &[f64], store: &Bitmaps) -> Vec<Option<crate::scene::image::Bitmap>> {
    let mut store = store.lock().unwrap_or_else(|p| p.into_inner());
    tokens
        .iter()
        .map(|&token| store.held(token as u32))
        .collect()
}

impl super::ViewSession {
    /// The blobs the page asked to decode since the last call.
    pub(crate) fn take_bitmap_decodes(&self) -> Vec<Decode> {
        std::mem::take(&mut self.bitmap_decodes.borrow_mut().wanted)
    }

    /// A decode finished: the bitmap joins the page's (within the budget) and the page hears it.
    pub(crate) fn bitmap_decoded(
        &mut self,
        job: u32,
        decoded: Result<DecodedBitmap, String>,
    ) -> Result<(), String> {
        let made = decoded.and_then(|DecodedBitmap(bitmap)| insert(&self.bitmaps, bitmap));
        let result = answer(made);
        self.eval(&format!(
            "typeof __lingxiaBitmapDone === 'function' && __lingxiaBitmapDone({job}, {result})"
        ))
    }

    /// Bytes the page's live bitmaps hold.
    pub fn image_bitmap_bytes(&self) -> usize {
        self.bitmaps
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .bytes()
    }
}
