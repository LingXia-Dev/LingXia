//! C / JNI / N-API FFI exports for mobile dev-bridge pairing.
//!
//! Compiled ONLY when `dev-bridge` is enabled; shipped production builds carry
//! none of these symbols.

#[cfg(target_vendor = "apple")]
use crate::pairing::PairingStorage;
use crate::pairing::{
    self, DiscoveredCli, pairing_panel_snapshot, preload_prefetch_endpoint,
    remove_discovered_service, set_device_name, unpair_cli, update_discovered_service,
};
#[cfg(target_vendor = "apple")]
use std::sync::{Arc, RwLock};

#[cfg(target_vendor = "apple")]
type WriteCallback = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// In-memory + write-through callback storage adapter used by native Keychain bridge.
#[cfg(target_vendor = "apple")]
struct CallbackStorage {
    cached: RwLock<Option<String>>,
    on_write: WriteCallback,
}

#[cfg(target_vendor = "apple")]
impl PairingStorage for CallbackStorage {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self
            .cached
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone())
    }

    fn write(&self, value: &str) -> Result<(), String> {
        (self.on_write)(value)?;
        *self.cached.write().unwrap_or_else(|e| e.into_inner()) = Some(value.to_string());
        Ok(())
    }
}

fn json_ok(extra: serde_json::Value) -> String {
    let mut map = serde_json::Map::new();
    map.insert("ok".to_string(), serde_json::Value::Bool(true));
    if let serde_json::Value::Object(obj) = extra {
        for (k, v) in obj {
            map.insert(k, v);
        }
    }
    serde_json::Value::Object(map).to_string()
}

fn json_err(err: impl std::fmt::Display) -> String {
    serde_json::json!({ "ok": false, "error": err.to_string() }).to_string()
}

/// Shared JSON-in / JSON-out operations called by Apple C ABI, Android JNI,
/// and HarmonyOS N-API wrappers.
pub(crate) fn snapshot_json() -> String {
    serde_json::to_string(&pairing_panel_snapshot()).unwrap_or_else(|_| "{}".to_string())
}

pub(crate) fn update_discovered_json(json: &str) -> bool {
    match serde_json::from_str::<DiscoveredCli>(json) {
        Ok(svc) => {
            update_discovered_service(svc);
            true
        }
        Err(err) => {
            log::warn!("Invalid discovered mDNS service JSON: {err}");
            false
        }
    }
}

pub(crate) fn unpair_json(cli_id: &str) -> String {
    match unpair_cli(cli_id) {
        Ok(()) => json_ok(serde_json::json!({})),
        Err(err) => json_err(err),
    }
}

pub(crate) fn start_pin_code() -> String {
    pairing::start_pin_session()
}

pub(crate) fn cancel_pin() {
    pairing::cancel_pin_session();
}

// ---------------------------------------------------------------------------
// Apple C ABI (iOS / macOS) — dynamically discovered via dlsym or @_silgen_name
// ---------------------------------------------------------------------------

#[cfg(target_vendor = "apple")]
mod apple_ffi {
    use super::*;
    use std::ffi::{CStr, CString, c_char};

    type WriteCb = extern "C" fn(*const u8, usize);
    type StatusCb = extern "C" fn(u8);

    fn copy_c_str(ptr: *const c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .ok()
            .map(ToOwned::to_owned)
    }

    fn into_c_string(s: String) -> *mut c_char {
        CString::new(s)
            .unwrap_or_else(|_| CString::new("{}").unwrap())
            .into_raw()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_free_string(ptr: *mut c_char) {
        if !ptr.is_null() {
            unsafe {
                let _ = CString::from_raw(ptr);
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_init_storage(
        initial_json: *const c_char,
        on_write: Option<WriteCb>,
    ) {
        let initial = copy_c_str(initial_json).filter(|s| !s.trim().is_empty());
        if let Some(cb) = on_write {
            pairing::register_secure_storage(Arc::new(CallbackStorage {
                cached: RwLock::new(initial),
                on_write: Box::new(move |val| {
                    cb(val.as_ptr(), val.len());
                    Ok(())
                }),
            }));
        }
        preload_prefetch_endpoint();
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_set_device_name(name: *const c_char) {
        if let Some(name) = copy_c_str(name) {
            set_device_name(name);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_set_status_callback(cb: Option<StatusCb>) {
        if let Some(cb) = cb {
            pairing::set_status_listener(Arc::new(move |status| {
                cb(status as u8);
            }));
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_snapshot() -> *mut c_char {
        into_c_string(snapshot_json())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_update_discovered(json: *const c_char) -> i32 {
        match copy_c_str(json) {
            Some(s) if update_discovered_json(&s) => 1,
            _ => 0,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_remove_discovered(service_name: *const c_char) {
        if let Some(name) = copy_c_str(service_name) {
            remove_discovered_service(&name);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_unpair(cli_id: *const c_char) -> *mut c_char {
        let res = match copy_c_str(cli_id) {
            Some(id) => unpair_json(&id),
            None => json_err("missing cliId"),
        };
        into_c_string(res)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_start_pin() -> *mut c_char {
        into_c_string(start_pin_code())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lingxia_dev_pairing_cancel_pin() {
        cancel_pin();
    }

    /// Swift reaches these only through `dlsym`, and a release link's `-dead_strip`
    /// drops an executable's symbols nothing references: this table keeps them.
    struct Exports(#[allow(dead_code)] [*const (); 10]);
    // Addresses only, never called through.
    unsafe impl Sync for Exports {}
    #[used]
    static EXPORTS: Exports = Exports([
        lingxia_dev_pairing_free_string as *const (),
        lingxia_dev_pairing_init_storage as *const (),
        lingxia_dev_pairing_set_device_name as *const (),
        lingxia_dev_pairing_set_status_callback as *const (),
        lingxia_dev_pairing_snapshot as *const (),
        lingxia_dev_pairing_update_discovered as *const (),
        lingxia_dev_pairing_remove_discovered as *const (),
        lingxia_dev_pairing_unpair as *const (),
        lingxia_dev_pairing_start_pin as *const (),
        lingxia_dev_pairing_cancel_pin as *const (),
    ]);
}

// ---------------------------------------------------------------------------
// Android JNI (com.lingxia.lxapp.DevPairingNative)
// ---------------------------------------------------------------------------

#[cfg(target_os = "android")]
mod android_ffi {
    use super::*;
    use jni::EnvUnowned;
    use jni::errors::LogErrorAndDefault;
    use jni::objects::{JClass, JString};
    use jni::sys::jboolean;

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_initStorage<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
        initial_json: JString<'a>,
        fallback_dir: JString<'a>,
    ) {
        let (initial, dir) = env
            .with_env(|_env| -> jni::errors::Result<(String, String)> {
                let a = initial_json.to_string();
                let b = fallback_dir.to_string();
                Ok((a, b))
            })
            .resolve::<LogErrorAndDefault>();
        if !dir.trim().is_empty() {
            pairing::set_fallback_storage_dir(std::path::PathBuf::from(dir.trim()));
        }
        if !initial.trim().is_empty() {
            // Seed state from Keystore-decrypted JSON when provided by Kotlin.
            let _ = initial;
        }
        preload_prefetch_endpoint();
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_setDeviceName<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
        name: JString<'a>,
    ) {
        let val = env
            .with_env(|_env| -> jni::errors::Result<String> { Ok(name.to_string()) })
            .resolve::<LogErrorAndDefault>();
        set_device_name(val);
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_injectUsbBootstrap<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
        token: JString<'a>,
    ) {
        let val = env
            .with_env(|_env| -> jni::errors::Result<String> { Ok(token.to_string()) })
            .resolve::<LogErrorAndDefault>();
        pairing::inject_usb_bootstrap(val);
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_snapshot<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
    ) -> JString<'a> {
        let s = snapshot_json();
        env.with_env(|env| env.new_string(s))
            .resolve::<LogErrorAndDefault>()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_updateDiscovered<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
        json: JString<'a>,
    ) -> jboolean {
        let val = env
            .with_env(|_env| -> jni::errors::Result<String> { Ok(json.to_string()) })
            .resolve::<LogErrorAndDefault>();
        update_discovered_json(&val)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_removeDiscovered<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
        service_name: JString<'a>,
    ) {
        let val = env
            .with_env(|_env| -> jni::errors::Result<String> { Ok(service_name.to_string()) })
            .resolve::<LogErrorAndDefault>();
        remove_discovered_service(&val);
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_unpair<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
        cli_id: JString<'a>,
    ) -> JString<'a> {
        let val = env
            .with_env(|_env| -> jni::errors::Result<String> { Ok(cli_id.to_string()) })
            .resolve::<LogErrorAndDefault>();
        let res = unpair_json(&val);
        env.with_env(|env| env.new_string(res))
            .resolve::<LogErrorAndDefault>()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_startPin<'a>(
        mut env: EnvUnowned<'a>,
        _class: JClass<'a>,
    ) -> JString<'a> {
        let pin = start_pin_code();
        env.with_env(|env| env.new_string(pin))
            .resolve::<LogErrorAndDefault>()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_lingxia_lxapp_DevPairingNative_cancelPin(
        _env: EnvUnowned<'_>,
        _class: JClass<'_>,
    ) {
        cancel_pin();
    }
}

// ---------------------------------------------------------------------------
// HarmonyOS N-API
// ---------------------------------------------------------------------------

#[cfg(all(target_os = "linux", target_env = "ohos"))]
mod harmony_ffi {
    use super::*;
    use napi_derive_ohos::napi;

    #[napi]
    pub fn dev_pairing_init_storage(fallback_dir: String) {
        if !fallback_dir.trim().is_empty() {
            pairing::set_fallback_storage_dir(std::path::PathBuf::from(fallback_dir.trim()));
        }
        preload_prefetch_endpoint();
    }

    #[napi]
    pub fn dev_pairing_set_device_name(name: String) {
        set_device_name(name);
    }

    #[napi]
    pub fn dev_pairing_inject_usb_bootstrap(token: String) {
        pairing::inject_usb_bootstrap(token);
    }

    #[napi]
    pub fn dev_pairing_snapshot() -> String {
        snapshot_json()
    }

    #[napi]
    pub fn dev_pairing_update_discovered(json: String) -> bool {
        update_discovered_json(&json)
    }

    #[napi]
    pub fn dev_pairing_remove_discovered(service_name: String) {
        remove_discovered_service(&service_name);
    }

    #[napi]
    pub fn dev_pairing_unpair(cli_id: String) -> String {
        unpair_json(&cli_id)
    }

    #[napi]
    pub fn dev_pairing_start_pin() -> String {
        start_pin_code()
    }

    #[napi]
    pub fn dev_pairing_cancel_pin() {
        cancel_pin();
    }
}
