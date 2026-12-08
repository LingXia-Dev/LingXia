use crate::i18n::{js_invalid_parameter_error, js_service_unavailable_error};
use lxapp::LxApp;
use lxapp::lx::LxPluginScope;
use rong::function::Optional;
use rong::{
    FromJSValue, IntoJSValue, JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue,
    Promise,
};
use rong_storage::{Storage as RongStorage, StorageOptions};

const STORAGE_MAX_KEY_BYTES: u32 = 1024; // match module defaults
const STORAGE_PLUGIN_KEY_OVERHEAD_BYTES: u32 = 256;
const STORAGE_MAX_VALUE_BYTES: u32 = 5 * 1024 * 1024;
const STORAGE_MAX_DATA_BYTES: u32 = 20 * 1024 * 1024;
const PLUGIN_KEY_PREFIX: &str = "\0plugin:";

fn storage_options() -> StorageOptions {
    StorageOptions {
        max_key_size: Some(STORAGE_MAX_KEY_BYTES + STORAGE_PLUGIN_KEY_OVERHEAD_BYTES),
        max_value_size: Some(STORAGE_MAX_VALUE_BYTES),
        max_data_size: Some(STORAGE_MAX_DATA_BYTES),
    }
}

#[derive(Clone)]
struct LxStorageService {
    storage: RongStorage,
    /// The storage module's JS object; `lx.storage` forwards to it.
    native: JSObject,
}

impl JSContextService for LxStorageService {
    fn on_shutdown(&self) {
        // Close the database so the next LxApp restart can reopen the same
        // path, even if JS still holds the old context's objects.
        self.storage.close();
    }
}

/// Opens the database on first use, so a Logic context that never touches
/// `lx.storage` never opens it.
fn native_storage(ctx: &JSContext) -> JSResult<JSObject> {
    if let Some(existing) = ctx.get_service::<LxStorageService>() {
        return Ok(existing.native.clone());
    }
    let lxapp = LxApp::from_ctx(ctx)?;
    if lxapp.storage_file_path.as_os_str().is_empty() {
        return Err(js_service_unavailable_error(
            "Storage path is not configured for this app",
        ));
    }
    let storage = RongStorage::new(lxapp.storage_file_path.clone(), storage_options())?;
    let native = JSObject::from_js_value(ctx, storage.clone().into_js_value(ctx))?;
    ctx.set_service::<LxStorageService>(LxStorageService {
        storage,
        native: native.clone(),
    });
    Ok(native)
}

fn native_method(ctx: &JSContext, name: &str) -> JSResult<(JSObject, JSFunc)> {
    let native = native_storage(ctx)?;
    let method: JSFunc = native.get(name)?;
    Ok((native, method))
}

/// Room a KV write asks for on a full device: redb copies the B-tree path it
/// touches, so even a delete needs some.
const KV_WRITE_ROOM_BYTES: u64 = 1024 * 1024;

fn is_storage_full(error: &rong::RongJSError) -> bool {
    error
        .as_host_error()
        .and_then(|host| host.reason())
        .is_some_and(|reason| reason == rong_storage::STORAGE_FULL)
}

/// A KV write. On a full device it makes room for `needed` bytes on the store's
/// volume and retries once; when no room can be made it fails `storageFull` with
/// what the user must free.
async fn write_making_room<F>(ctx: &JSContext, method: &str, needed: u64, call: F) -> JSResult<()>
where
    F: Fn(JSObject, &JSFunc) -> JSResult<Promise>,
{
    let (native, func) = native_method(ctx, method)?;
    let first: JSResult<JSValue> = call(native.clone(), &func)?.into_future().await;
    match first {
        Ok(_) => Ok(()),
        Err(error) if is_storage_full(&error) => {
            let lxapp = LxApp::from_ctx(ctx)?;
            if let Err(short) = lingxia_service::storage::make_room(
                &lxapp.storage_file_path,
                needed,
                lingxia_service::storage::Room::AfterFull,
                &[],
            ) {
                return Err(crate::fs::storage::storage_full_to_js(short));
            }
            match call(native, &func)?.into_future::<JSValue>().await {
                Ok(_) => Ok(()),
                Err(error) if is_storage_full(&error) => {
                    Err(crate::fs::storage::storage_full_to_js(
                        lingxia_service::storage::StorageShort::unknown(),
                    ))
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

fn plugin_prefix(plugin_id: &str) -> String {
    format!("{PLUGIN_KEY_PREFIX}{plugin_id}:")
}

fn scoped_key(plugin_id: Option<&str>, key: &str) -> JSResult<String> {
    if key.contains('\0') {
        return Err(js_invalid_parameter_error(
            "storage key must not contain NUL bytes",
        ));
    }
    if key.len() > STORAGE_MAX_KEY_BYTES as usize {
        // Checked here: the storage module's own limit is raised to fit the plugin prefix.
        return Err(js_invalid_parameter_error(format!(
            "storage key exceeds {STORAGE_MAX_KEY_BYTES} bytes"
        )));
    }
    match plugin_id {
        Some(pid) => Ok(format!("{}{key}", plugin_prefix(pid))),
        None => Ok(key.to_string()),
    }
}

async fn raw_list(ctx: &JSContext, prefix: Option<&str>) -> JSResult<Vec<String>> {
    let (native, list) = native_method(ctx, "list")?;
    let pending: Promise = match prefix {
        Some(prefix) => list.call(Some(native), (prefix.to_string(),))?,
        None => list.call(Some(native), ())?,
    };
    let iterator: JSObject = pending.into_future().await?;
    let next: JSFunc = iterator.get("next")?;
    let mut keys = Vec::new();
    loop {
        let step: JSObject = next.call(Some(iterator.clone()), ())?;
        if step.get::<_, bool>("done")? {
            return Ok(keys);
        }
        keys.push(step.get::<_, String>("value")?);
    }
}

async fn storage_get_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    key: String,
    options: Optional<JSObject>,
) -> JSResult<JSValue> {
    let key = scoped_key(plugin_id.as_deref(), &key)?;
    let decode = match options.0 {
        Some(options) => options
            .get::<_, Option<JSFunc>>("decode")
            .map_err(|error| error.at_field("decode").at_argument(2))?,
        None => None,
    };
    let (native, get) = native_method(&ctx, "get")?;
    let pending: Promise = get.call(Some(native), (key,))?;
    let value: JSValue = pending.into_future().await?;
    match decode {
        Some(decode) if !value.is_undefined() => decode.call(None, (value,)),
        _ => Ok(value),
    }
}

async fn storage_set_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    key: String,
    value: JSValue,
) -> JSResult<()> {
    let key = scoped_key(plugin_id.as_deref(), &key)?;
    let needed = (STORAGE_MAX_VALUE_BYTES as u64).saturating_add(KV_WRITE_ROOM_BYTES);
    let written = write_making_room(&ctx, "set", needed, |native, set| {
        set.call(Some(native), (key.clone(), value.clone()))
    })
    .await;
    let Err(error) = written else {
        return Ok(());
    };
    match refusal(&ctx, &error) {
        Some((code, message)) if code == rong::error::E_OUT_OF_RANGE => {
            // rong_storage gives the store-size refusal no reason of its own; its message is the only tell.
            if message.starts_with("Storage size") {
                Err(store_quota_error(&ctx).await)
            } else {
                Err(js_invalid_parameter_error(&message))
            }
        }
        Some((code, message)) if code == rong::error::E_TYPE => {
            Err(js_invalid_parameter_error(&message))
        }
        _ => Err(error),
    }
}

/// The storage module's code and message for a refusal. The storage module gives every limit
/// one range code; the key is checked before it, so a range refusal is the value or the whole
/// store, and only the store's size is LingXia's quota. Its promise rejects with a thrown error,
/// not a host error.
fn refusal(ctx: &JSContext, error: &rong::RongJSError) -> Option<(String, String)> {
    if let Some(host) = error.as_host_error() {
        return Some((host.code.to_string(), host.message.clone()));
    }
    let thrown = error.thrown_value(ctx)?.into_object()?;
    let code = thrown.get::<_, String>("code").ok()?;
    let message = thrown.get::<_, String>("message").unwrap_or_default();
    Some((code, message))
}

/// `E_QUOTA` `storageQuotaExceeded` with a `StorageQuotaErrorData` for the store.
async fn store_quota_error(ctx: &JSContext) -> rong::RongJSError {
    let limit = STORAGE_MAX_DATA_BYTES as f64;
    let data = match store_used_bytes(ctx).await {
        Ok(used) => rong::err_data!({ quota: "storage", limitBytes: (limit), usedBytes: (used) }),
        Err(_) => rong::err_data!({ quota: "storage", limitBytes: (limit) }),
    };
    rong::HostError::new(
        lingxia_error::code::QUOTA,
        format!("lx.storage would pass its {STORAGE_MAX_DATA_BYTES}-byte limit"),
    )
    .with_reason("storageQuotaExceeded")
    .with_data(data)
    .into()
}

async fn store_used_bytes(ctx: &JSContext) -> JSResult<f64> {
    let (native, info) = native_method(ctx, "info")?;
    let pending: Promise = info.call(Some(native), ())?;
    let raw: JSObject = pending.into_future().await?;
    raw.get::<_, f64>("currentSize")
}

async fn storage_has_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    key: String,
) -> JSResult<bool> {
    let key = scoped_key(plugin_id.as_deref(), &key)?;
    let (native, has) = native_method(&ctx, "has")?;
    let pending: Promise = has.call(Some(native), (key,))?;
    pending.into_future().await
}

async fn storage_delete_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    key: String,
) -> JSResult<()> {
    let key = scoped_key(plugin_id.as_deref(), &key)?;
    delete_key(&ctx, key).await
}

async fn delete_key(ctx: &JSContext, key: String) -> JSResult<()> {
    write_making_room(ctx, "delete", KV_WRITE_ROOM_BYTES, |native, delete| {
        delete.call(Some(native), (key.clone(),))
    })
    .await
}

async fn storage_clear_scoped(ctx: JSContext, plugin_id: Option<String>) -> JSResult<()> {
    match plugin_id {
        None => {
            let all_keys = raw_list(&ctx, None).await?;
            if !all_keys.iter().any(|k| k.starts_with(PLUGIN_KEY_PREFIX)) {
                return write_making_room(&ctx, "clear", KV_WRITE_ROOM_BYTES, |native, clear| {
                    clear.call(Some(native), ())
                })
                .await;
            }
            for key in all_keys {
                if !key.starts_with(PLUGIN_KEY_PREFIX) {
                    delete_key(&ctx, key).await?;
                }
            }
            Ok(())
        }
        Some(pid) => {
            let pfx = plugin_prefix(&pid);
            let keys = raw_list(&ctx, Some(&pfx)).await?;
            if keys.is_empty() {
                return Ok(());
            }
            for key in keys {
                delete_key(&ctx, key).await?;
            }
            Ok(())
        }
    }
}

/// The module resolves `list` to a JS iterator; `Storage.list` is an array.
async fn storage_list_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    prefix: Optional<String>,
) -> JSResult<Vec<String>> {
    if let Some(p) = prefix.0.as_deref()
        && p.contains('\0')
    {
        return Err(js_invalid_parameter_error(
            "storage prefix must not contain NUL bytes",
        ));
    }
    match plugin_id {
        None => {
            let keys = raw_list(&ctx, prefix.0.as_deref()).await?;
            Ok(keys
                .into_iter()
                .filter(|k| !k.starts_with(PLUGIN_KEY_PREFIX))
                .collect())
        }
        Some(pid) => {
            let pfx = plugin_prefix(&pid);
            let full_prefix = match prefix.0 {
                Some(p) => format!("{pfx}{p}"),
                None => pfx.clone(),
            };
            let keys = raw_list(&ctx, Some(&full_prefix)).await?;
            Ok(keys
                .into_iter()
                .filter_map(|k| k.strip_prefix(&pfx).map(str::to_string))
                .collect())
        }
    }
}

async fn storage_info_scoped(ctx: JSContext, plugin_id: Option<String>) -> JSResult<JSObject> {
    let (native, info) = native_method(&ctx, "info")?;
    let pending: Promise = info.call(Some(native), ())?;
    let raw: JSObject = pending.into_future().await?;
    let scoped_keys = storage_list_scoped(ctx.clone(), plugin_id, Optional(None)).await?;
    let out = JSObject::new(&ctx);
    out.set("usedBytes", raw.get::<_, f64>("currentSize")?)?;
    out.set("limitBytes", raw.get::<_, f64>("limitSize")?)?;
    out.set("keys", scoped_keys.len() as f64)?;
    Ok(out)
}

fn build_storage_namespace(ctx: &JSContext, plugin_id: Option<String>) -> JSResult<JSObject> {
    let object = JSObject::new(ctx);

    let p = plugin_id.clone();
    object.set(
        "get",
        JSFunc::new(ctx, move |ctx, key, options| {
            storage_get_scoped(ctx, p.clone(), key, options)
        })?
        .name("get")?,
    )?;
    let p = plugin_id.clone();
    object.set(
        "set",
        JSFunc::new(ctx, move |ctx, key, value| {
            storage_set_scoped(ctx, p.clone(), key, value)
        })?
        .name("set")?,
    )?;
    let p = plugin_id.clone();
    object.set(
        "has",
        JSFunc::new(ctx, move |ctx, key| storage_has_scoped(ctx, p.clone(), key))?.name("has")?,
    )?;
    let p = plugin_id.clone();
    object.set(
        "delete",
        JSFunc::new(ctx, move |ctx, key| {
            storage_delete_scoped(ctx, p.clone(), key)
        })?
        .name("delete")?,
    )?;
    let p = plugin_id.clone();
    object.set(
        "clear",
        JSFunc::new(ctx, move |ctx| storage_clear_scoped(ctx, p.clone()))?.name("clear")?,
    )?;
    let p = plugin_id.clone();
    object.set(
        "list",
        JSFunc::new(ctx, move |ctx, prefix| {
            storage_list_scoped(ctx, p.clone(), prefix)
        })?
        .name("list")?,
    )?;
    let p = plugin_id;
    object.set(
        "info",
        JSFunc::new(ctx, move |ctx| storage_info_scoped(ctx, p.clone()))?.name("info")?,
    )?;
    Ok(object)
}

fn storage_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    build_storage_namespace(ctx, None)
}

pub(crate) fn plugin_storage_namespace(
    ctx: &JSContext,
    scope: &LxPluginScope,
) -> JSResult<JSObject> {
    build_storage_namespace(ctx, Some(scope.plugin_id().to_string()))
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        const storage: "Storage<LxStorageValues>" = storage_namespace(ctx)?;
    }
}

#[cfg(test)]
mod tests {
    use super::{PLUGIN_KEY_PREFIX, STORAGE_MAX_KEY_BYTES, plugin_prefix, scoped_key};

    #[test]
    fn plugin_storage_keys_are_isolated_from_host_keys_and_forbid_nul_bytes() {
        let host_key = scoped_key(None, "token").unwrap();
        let plugin_a = scoped_key(Some("com.example.pay"), "token").unwrap();
        let plugin_b = scoped_key(Some("com.example.auth"), "token").unwrap();

        assert_eq!(host_key, "token");
        assert!(!host_key.starts_with(PLUGIN_KEY_PREFIX));
        assert!(plugin_a.starts_with(&plugin_prefix("com.example.pay")));
        assert!(plugin_b.starts_with(&plugin_prefix("com.example.auth")));
        assert_ne!(host_key, plugin_a);
        assert_ne!(plugin_a, plugin_b);

        // Neither host nor plugin may forge the NUL-prefixed namespace.
        assert!(scoped_key(None, "\0plugin:com.example.pay:token").is_err());
        assert!(scoped_key(Some("com.example.pay"), "bad\0key").is_err());

        // Logical key length cap applies before adding the internal plugin prefix.
        let max_logical = "k".repeat(STORAGE_MAX_KEY_BYTES as usize);
        assert!(scoped_key(Some("com.example.pay"), &max_logical).is_ok());
        let too_long = "k".repeat(STORAGE_MAX_KEY_BYTES as usize + 1);
        assert!(scoped_key(Some("com.example.pay"), &too_long).is_err());
    }
}
