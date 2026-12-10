//! The natives behind a page's `fetch`: the page asks for a package file, managed `lx://` URI or
//! granted http(s) URL, the host reads it under the fetch cap, and the page takes the body as an
//! `ArrayBuffer` in the call that tells it.
use crate::engine::{JSArrayBuffer, JSContext, JSFunc, JSValue};
use rong::IntoJSValue as _;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Fetch ids, for every page in the process: a load an old isolate started before a hot swap
/// finds nothing of the new one's when it lands.
static NEXT_FETCH: AtomicU32 = AtomicU32::new(1);

/// The page's fetches, by the id it holds.
#[derive(Default)]
pub(super) struct Fetches {
    /// Asked for and not yet handed to the host.
    wanted: Vec<(u32, String)>,
    /// In flight; an id the page gave up on meanwhile is dropped on arrival.
    loading: HashSet<u32>,
    /// Arrived bytes, until the page takes them in the call that tells it.
    arrived: HashMap<u32, Vec<u8>>,
}

pub(super) type Shared = Rc<RefCell<Fetches>>;

pub(super) fn install(context: &JSContext, fetches: &Shared) -> Result<(), String> {
    let global = context.global();
    let asked = Rc::clone(fetches);
    global
        .set(
            "__lingxiaFetch",
            JSFunc::new(context, move |path: String| {
                let id = NEXT_FETCH.fetch_add(1, Ordering::Relaxed);
                let mut fetches = asked.borrow_mut();
                fetches.wanted.push((id, path));
                fetches.loading.insert(id);
                f64::from(id)
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    let taken = Rc::clone(fetches);
    global
        .set(
            "__lingxiaTakeBytes",
            JSFunc::new(context, move |ctx: JSContext, id: f64| {
                match taken.borrow_mut().arrived.remove(&(id as u32)) {
                    // The body becomes the buffer's memory: a large one is never held twice.
                    Some(bytes) => {
                        Ok(JSArrayBuffer::from_bytes_owned(&ctx, bytes)?.into_js_value(&ctx))
                    }
                    None => Ok(JSValue::null(&ctx)),
                }
            })
            .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

impl super::ViewSession {
    /// The files the page asked for since the last call, by id.
    pub fn take_fetches(&self) -> Vec<(u32, String)> {
        std::mem::take(&mut self.fetches.borrow_mut().wanted)
    }

    /// A file the page fetched arrived or failed with the transport's `IMAGE_*: message`: the
    /// page hears it, and takes the bytes as an `ArrayBuffer` in that call.
    pub fn fetch_loaded(&mut self, id: u32, bytes: Result<Vec<u8>, String>) -> Result<(), String> {
        let fetches = Rc::clone(&self.fetches);
        let error = {
            let mut fetches = fetches.borrow_mut();
            if !fetches.loading.remove(&id) {
                return Ok(());
            }
            match bytes {
                Ok(bytes) => {
                    fetches.arrived.insert(id, bytes);
                    "null".to_owned()
                }
                Err(error) => fetch_error(&error).to_string(),
            }
        };
        let result = self.eval(&format!(
            "typeof __lingxiaFetchDone === 'function' && __lingxiaFetchDone({id}, {error})"
        ));
        // Bytes the page did not take (it threw, or no longer waits) are not kept.
        fetches.borrow_mut().arrived.remove(&id);
        result
    }
}

/// `{ code, message }` for a failed fetch: the transport's error code, as `fetch` tells it apart.
fn fetch_error(error: &str) -> serde_json::Value {
    use crate::scene::image::{ImageError, ImageErrorCode};
    let error = ImageError::from_loader(error);
    let code = match error.code {
        ImageErrorCode::NotFound => "not-found",
        ImageErrorCode::TooLarge => "too-large",
        ImageErrorCode::Network => "network",
        _ => "refused",
    };
    serde_json::json!({ "code": code, "message": error.message })
}
