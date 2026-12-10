//! The capability-free web globals rong provides: `URL`/`URLSearchParams`, `atob`/`btoa`,
//! `TextEncoder`/`TextDecoder` and `Blob`/`File`.
use super::{JSArrayBuffer, JSContext, JSFunc, JSObject, JSValue};
use rong::{IntoJSValue as _, Source};

// rong's `Blob` reads need a task executor the View worker does not run; these resolve in place.
// Goes when rong's `Blob` reads settle without an executor.
const BLOB_READS: &str = r#"(() => {
const bytes = globalThis.__lingxiaBlobBytes;
const read = (name, from) => ({ configurable: true, writable: true, value: { [name]() {
  try { return Promise.resolve(from(bytes(this))); } catch (error) { return Promise.reject(error); }
} }[name] });
for (const Type of [Blob, File]) Object.defineProperties(Type.prototype, {
  arrayBuffer: read('arrayBuffer', buffer => buffer),
  bytes: read('bytes', buffer => new Uint8Array(buffer)),
  text: read('text', buffer => new TextDecoder().decode(buffer)),
});
})()"#;

/// Gives a fresh page context rong's web globals before its module runs.
pub(crate) fn install(context: &JSContext) -> Result<(), String> {
    rong_url::init(context).map_err(|e| e.to_string())?;
    rong_encoding::init(context).map_err(|e| e.to_string())?;
    rong_buffer::init(context).map_err(|e| e.to_string())?;
    let bytes = JSFunc::new(context, |ctx: JSContext, blob: JSValue| {
        Ok::<JSValue, rong::RongJSError>(
            JSArrayBuffer::from_bytes(&ctx, &blob_bytes(blob)?)?.into_js_value(&ctx),
        )
    })
    .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaBlobBytes", bytes)
        .map_err(|e| e.to_string())?;
    context
        .eval::<()>(Source::from_bytes(BLOB_READS))
        .map_err(|e| super::js_error(context, e))
}

/// A `Blob`'s bytes (a `File`'s too), copied out.
pub(crate) fn blob_bytes(value: JSValue) -> rong::JSResult<Vec<u8>> {
    let not_blob =
        || rong::HostError::new(rong::error::E_INVALID_ARG, "not a Blob").with_name("TypeError");
    let object: JSObject = value.into_object().ok_or_else(not_blob)?;
    if let Ok(blob) = object.borrow::<rong_buffer::Blob>() {
        return Ok(blob.bytes_ref().to_vec());
    }
    let file = object
        .borrow::<rong_buffer::File>()
        .map_err(|_| not_blob())?;
    Ok(file.bytes_ref().to_vec())
}
