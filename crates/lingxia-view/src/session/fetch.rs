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
    /// Asked for and not yet handed to the host: id, source, and whether it is a `HEAD`.
    wanted: Vec<(u32, String, bool)>,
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
            JSFunc::new(
                context,
                move |path: String, head: rong::function::Optional<bool>| {
                    let id = NEXT_FETCH.fetch_add(1, Ordering::Relaxed);
                    let mut fetches = asked.borrow_mut();
                    fetches.wanted.push((id, path, head.0.unwrap_or(false)));
                    fetches.loading.insert(id);
                    f64::from(id)
                },
            )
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
    /// The files the page asked for since the last call, by id, with whether each is a `HEAD`.
    pub fn take_fetches(&self) -> Vec<(u32, String, bool)> {
        std::mem::take(&mut self.fetches.borrow_mut().wanted)
    }

    /// A file the page fetched arrived or failed with the transport's `IMAGE_*: message`: the
    /// page hears it, and takes the bytes as an `ArrayBuffer` in that call.
    pub fn fetch_loaded(&mut self, id: u32, bytes: Result<Vec<u8>, String>) -> Result<(), String> {
        self.fetch_answered(
            id,
            bytes.map(|body| crate::platform::FetchAnswer {
                body,
                status: 200,
                content_type: None,
            }),
        )
    }

    /// A fetch answered with its status and type, or failed with the transport's
    /// `IMAGE_*: message`.
    pub fn fetch_answered(
        &mut self,
        id: u32,
        answer: Result<crate::platform::FetchAnswer, String>,
    ) -> Result<(), String> {
        let fetches = Rc::clone(&self.fetches);
        let (error, status, content_type) = {
            let mut fetches = fetches.borrow_mut();
            if !fetches.loading.remove(&id) {
                return Ok(());
            }
            match answer {
                Ok(answer) => {
                    fetches.arrived.insert(id, answer.body);
                    let content_type = serde_json::to_string(&answer.content_type)
                        .unwrap_or_else(|_| "null".into());
                    ("null".to_owned(), answer.status, content_type)
                }
                Err(error) => (fetch_error(&error).to_string(), 0, "null".to_owned()),
            }
        };
        let result = self.eval(&format!(
            "typeof __lingxiaFetchDone === 'function' && __lingxiaFetchDone({id}, {error}, {status}, {content_type})"
        ));
        // Bytes the page did not take (it threw, or no longer waits) are not kept.
        fetches.borrow_mut().arrived.remove(&id);
        result
    }
}

/// `{ code, message }` for a failed fetch: the transport's error code, as `fetch` tells it apart.
fn fetch_error(error: &str) -> serde_json::Value {
    use crate::scene::image::{ImageError, ImageErrorCode};
    if let Some(message) = error.strip_prefix("E_PERMISSION_DENIED: ") {
        return serde_json::json!({ "code": "E_PERMISSION_DENIED", "message": message });
    }
    let error = ImageError::from_loader(error);
    let code = match error.code {
        ImageErrorCode::NotFound => "not-found",
        ImageErrorCode::TooLarge => "too-large",
        ImageErrorCode::Network => "network",
        _ => "refused",
    };
    serde_json::json!({ "code": code, "message": error.message })
}
