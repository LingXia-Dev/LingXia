use crate::AssetFileEntry;
use crate::traits::app_runtime::AppRuntime;
use crate::traits::app_runtime::ShowLxApp;
use crate::traits::media_interaction::MediaKind;
use libc::free;
use lingxia_error::Error;
use log::warn;
use napi_ohos::JsValue;
use napi_ohos::bindgen_prelude::{Env, Object};
use ohos_raw_sys::*;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_void};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::Duration;

/// HarmonyOS Platform implementation
///
/// # Resource Manager Lifetime
///
/// The `resource_manager` field holds a pointer to a HarmonyOS NativeResourceManager.
/// According to HarmonyOS documentation:
/// - The NativeResourceManager is owned by the JS layer
/// - `OH_ResourceManager_InitNativeResourceManager` only creates a native wrapper
///   around the existing JS ResourceManager object
/// - There is NO corresponding `OH_ResourceManager_Release` function
/// - The JS garbage collector handles the actual cleanup
///
/// Therefore, we do NOT free the resource_manager pointer in Drop - it's a borrowed
/// reference that remains valid as long as the JS ResourceManager object is alive.
pub struct Platform {
    pub data_dir: String,
    pub cache_dir: String,
    /// Preferred languages, `,`-joined, most preferred first.
    pub languages: String,
    /// Pointer to HarmonyOS NativeResourceManager (owned by JS layer, do not free)
    resource_manager: Option<*mut NativeResourceManager>,
}

impl crate::traits::update::StoreUpdate for Platform {
    async fn open_store_listing(
        &self,
        update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<(), Error> {
        open_harmony_store(self, update).await
    }

    // AppGallery has no in-app prompt to raise.
    async fn present_store_prompt(
        &self,
        _update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<crate::traits::update::StorePrompt, Error> {
        Ok(crate::traits::update::StorePrompt::UseRuntimeDialog)
    }
}

impl crate::traits::update::UpdateService for Platform {
    // AppGallery delivers updates.
    fn self_update_supported(&self) -> bool {
        false
    }

    // Moot: without self-update every install takes the store path.
    fn installed_from_store(&self) -> bool {
        false
    }

    fn install_update(&self, _package_path: &Path, _info_json: &str) -> Result<(), Error> {
        Err(Error::not_supported(
            "installing a host update on HarmonyOS".to_string(),
        ))
    }
}

async fn open_harmony_store(
    platform: &Platform,
    update: &crate::traits::update::StoreUpdateInfo,
) -> Result<(), Error> {
    use crate::traits::links::Links;
    let Some(url) = harmony_store_open_url(platform, update) else {
        return Err(Error::internal("the store listing has no URL"));
    };
    platform
        .open_url(crate::traits::links::OpenUrlRequest {
            owner_appid: String::new(),
            owner_session_id: 0,
            url,
            target: crate::traits::links::OpenUrlTarget::External,
        })
        .await?;
    Ok(())
}

/// The caller's `storeUrl` already carries the bundle-name `appmarket://`
/// scheme; otherwise the bundle's AppGallery listing.
fn harmony_store_open_url(
    platform: &Platform,
    update: &crate::traits::update::StoreUpdateInfo,
) -> Option<String> {
    update.listing_url().or_else(|| {
        let bundle = platform.get_app_identifier().ok()?;
        let bundle = bundle.trim();
        (!bundle.is_empty()).then(|| format!("appmarket://details?id={bundle}"))
    })
}

// Note: No Drop impl needed for Platform because:
// 1. resource_manager is borrowed from JS layer (no manual cleanup needed)
// 2. All other fields are simple types (String, Option) that auto-drop
// 3. If JS ResourceManager is destroyed, the native pointer becomes invalid but
//    that's fine because Platform should be destroyed before JS cleanup anyway

impl Clone for Platform {
    fn clone(&self) -> Self {
        Platform {
            data_dir: self.data_dir.clone(),
            cache_dir: self.cache_dir.clone(),
            languages: self.languages.clone(),
            resource_manager: self.resource_manager,
        }
    }
}

unsafe impl Send for Platform {}
unsafe impl Sync for Platform {}

const ZERO_REQUEST_ID: &str = "00000000-0000-0000-0000-000000000000";

struct RequestState {
    sender: Option<mpsc::Sender<i32>>,
    result: Option<i32>,
}

static REQUEST_CHANNELS: LazyLock<Mutex<HashMap<String, RequestState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

unsafe extern "C" fn on_media_copy_prepared(result: i32, request_id: ffi::MediaLibrary_RequestId) {
    let request_key = request_id_to_string(&request_id);
    let mut map = REQUEST_CHANNELS.lock().expect("REQUEST_CHANNELS poisoned");
    let mut remove_entry = false;

    if let Some(state) = map.get_mut(&request_key) {
        if let Some(sender) = state.sender.take() {
            let _ = sender.send(result);
            remove_entry = true;
        } else {
            state.result = Some(result);
        }
    } else {
        map.insert(
            request_key.clone(),
            RequestState {
                sender: None,
                result: Some(result),
            },
        );
    }

    if remove_entry {
        map.remove(&request_key);
    }
}

fn request_id_to_string(id: &ffi::MediaLibrary_RequestId) -> String {
    let mut bytes = Vec::new();
    for &ch in &id.request_id {
        if ch == 0 {
            break;
        }
        bytes.push(ch);
    }
    String::from_utf8_lossy(&bytes).to_string()
}

fn insert_request_channel(request_key: &str, sender: mpsc::Sender<i32>) {
    let mut map = REQUEST_CHANNELS.lock().expect("REQUEST_CHANNELS poisoned");

    if let Some(state) = map.get_mut(request_key) {
        if let Some(result) = state.result.take() {
            map.remove(request_key);
            drop(map);
            let _ = sender.send(result);
        } else {
            state.sender = Some(sender);
        }
    } else {
        map.insert(
            request_key.to_string(),
            RequestState {
                sender: Some(sender),
                result: None,
            },
        );
    }
}

fn cleanup_request_channel(request_key: &str) {
    let _ = REQUEST_CHANNELS
        .lock()
        .expect("REQUEST_CHANNELS poisoned")
        .remove(request_key);
}

struct ManagerGuard(*mut ffi::OH_MediaAssetManager);

impl Drop for ManagerGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                let code = ffi::OH_MediaAssetManager_Release(self.0);
                if code != ffi::MEDIA_LIBRARY_OK {
                    warn!("Failed to release OH_MediaAssetManager, code={}", code);
                }
            }
        }
    }
}

impl Platform {
    /// Create a new Platform instance
    pub fn new(
        data_dir: String,
        cache_dir: String,
        env: Env,
        resource_manager: Option<Object>,
        languages: String,
    ) -> Result<Self, Error> {
        let resource_manager_ptr = if let Some(resource_manager) = resource_manager {
            // Extract the native ResourceManager pointer from the JS object once during
            // NAPI initialization. Reinitializing it from cloned Platform values can crash
            // Ark/NAPI when clones are made from async platform code.
            let native_mgr = unsafe {
                OH_ResourceManager_InitNativeResourceManager(env.raw(), resource_manager.raw())
            };

            if native_mgr.is_null() {
                return Err(Error::internal(
                    "Failed to initialize NativeResourceManager".to_string(),
                ));
            }

            Some(native_mgr)
        } else {
            None
        };

        Ok(Platform {
            data_dir,
            cache_dir,
            languages,
            resource_manager: resource_manager_ptr,
        })
    }

    /// Recursively collect all files from a directory
    fn collect_files_recursively<'a>(
        &'a self,
        dir_path: &str,
    ) -> Vec<Result<AssetFileEntry<'a>, Error>> {
        let mut all_files = Vec::new();

        if let Some(resource_manager) = self.resource_manager {
            // Use ResourceManager to list rawfile directory
            self.collect_files_from_rawfile(resource_manager, dir_path, &mut all_files);
        } else {
            all_files.push(Err(Error::not_found(
                "ResourceManager not available".to_string(),
            )));
        }

        all_files
    }

    /// Collect files from rawfile using ResourceManager
    fn collect_files_from_rawfile<'a>(
        &'a self,
        resource_manager: *mut NativeResourceManager,
        dir_path: &str,
        all_files: &mut Vec<Result<AssetFileEntry<'a>, Error>>,
    ) {
        let mut dirs_to_process = vec![dir_path.to_string()];

        while let Some(current_dir) = dirs_to_process.pop() {
            // Open directory
            let c_dir_path = match CString::new(current_dir.as_str()) {
                Ok(path) => path,
                Err(_) => continue,
            };

            let raw_dir =
                unsafe { OH_ResourceManager_OpenRawDir(resource_manager, c_dir_path.as_ptr()) };

            if raw_dir.is_null() {
                continue;
            }

            // Get directory count
            let count = unsafe { OH_ResourceManager_GetRawFileCount(raw_dir) };

            for i in 0..count {
                // Get file name
                let file_name_ptr = unsafe { OH_ResourceManager_GetRawFileName(raw_dir, i) };
                if file_name_ptr.is_null() {
                    continue;
                }

                let file_name = unsafe {
                    std::ffi::CStr::from_ptr(file_name_ptr)
                        .to_string_lossy()
                        .to_string()
                };

                if file_name.is_empty() {
                    continue;
                }

                let full_path = if current_dir.is_empty() || current_dir == "/" {
                    file_name.clone()
                } else {
                    format!("{}/{}", current_dir.trim_end_matches('/'), file_name)
                };

                // Check if it's a directory
                let is_directory = unsafe {
                    let c_full_path = CString::new(full_path.as_str()).unwrap_or_default();
                    OH_ResourceManager_IsRawDir(resource_manager, c_full_path.as_ptr())
                };

                if is_directory {
                    // It's a directory, add it to processing queue for recursive processing
                    dirs_to_process.push(full_path);
                } else {
                    // It's a file, try to read it
                    match self.read_asset(&full_path) {
                        Ok(reader) => {
                            all_files.push(Ok(AssetFileEntry {
                                path: full_path,
                                reader,
                            }));
                        }
                        Err(_) => {
                            // Skip files that can't be read
                        }
                    }
                }
            }

            // Close directory
            unsafe { OH_ResourceManager_CloseRawDir(raw_dir) };
        }
    }
    /// Open a raw file using the ResourceManager
    fn open_raw_file(&self, path: &str) -> Option<*mut RawFile> {
        if let Some(resource_manager) = self.resource_manager {
            let c_path = CString::new(path).ok()?;
            let raw_file =
                unsafe { OH_ResourceManager_OpenRawFile(resource_manager, c_path.as_ptr()) };
            if raw_file.is_null() {
                None
            } else {
                Some(raw_file)
            }
        } else {
            None
        }
    }

    pub(crate) fn copy_album_media_to_file_impl(
        &self,
        uri: &str,
        dest_path: &Path,
        kind: MediaKind,
    ) -> Result<(), Error> {
        if uri.is_empty() {
            return Err(Error::internal("URI must not be empty".to_string()));
        }

        if dest_path.as_os_str().is_empty() {
            return Err(Error::internal(
                "Destination path must not be empty".to_string(),
            ));
        }

        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                Error::internal(format!(
                    "Failed to create destination directory {}: {}",
                    parent.display(),
                    e
                ))
            })?;
        }

        let manager_ptr = unsafe { ffi::OH_MediaAssetManager_Create() };
        if manager_ptr.is_null() {
            return Err(Error::internal(
                "Failed to create OH_MediaAssetManager".to_string(),
            ));
        }

        let manager = ManagerGuard(manager_ptr);

        let uri_cstr = CString::new(uri)
            .map_err(|_| Error::internal("URI contains interior null byte".to_string()))?;
        let dest_string = dest_path.to_string_lossy();
        let dest_cstr = CString::new(dest_string.as_bytes()).map_err(|_| {
            Error::internal("Destination path contains interior null byte".to_string())
        })?;

        let request_options = ffi::MediaLibrary_RequestOptions {
            deliveryMode: ffi::MEDIA_LIBRARY_HIGH_QUALITY_MODE,
        };

        let (tx, rx) = mpsc::channel();

        let request_id = unsafe {
            match kind {
                MediaKind::Video => ffi::OH_MediaAssetManager_RequestVideoForPath(
                    manager.0,
                    uri_cstr.as_ptr(),
                    request_options,
                    dest_cstr.as_ptr(),
                    Some(on_media_copy_prepared),
                ),
                _ => ffi::OH_MediaAssetManager_RequestImageForPath(
                    manager.0,
                    uri_cstr.as_ptr(),
                    request_options,
                    dest_cstr.as_ptr(),
                    Some(on_media_copy_prepared),
                ),
            }
        };

        let request_key = request_id_to_string(&request_id);
        if request_key.is_empty() || request_key == ZERO_REQUEST_ID {
            return Err(Error::internal("Media request failed to start".to_string()));
        }

        insert_request_channel(&request_key, tx.clone());

        let result_code = match rx.recv_timeout(Duration::from_secs(20)) {
            Ok(code) => code,
            Err(_) => {
                cleanup_request_channel(&request_key);
                return Err(Error::internal(
                    "Timed out waiting for media request".to_string(),
                ));
            }
        };

        if result_code != ffi::MEDIA_LIBRARY_OK {
            cleanup_request_channel(&request_key);
            return Err(Error::internal(format!(
                "Media request failed with code {}",
                result_code
            )));
        }

        cleanup_request_channel(&request_key);

        if !dest_path.exists() {
            return Err(Error::internal(
                "Destination file was not created".to_string(),
            ));
        }

        Ok(())
    }
}

impl AppRuntime for Platform {
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        if let Some(raw_file) = self.open_raw_file(path) {
            let file_size = unsafe { OH_ResourceManager_GetRawFileSize(raw_file) };

            if file_size <= 0 {
                unsafe { OH_ResourceManager_CloseRawFile(raw_file) };
                return Err(Error::not_found(format!(
                    "Asset '{}' is empty or not found",
                    path
                )));
            }

            // Read the entire file content as bytes
            let mut buffer = vec![0u8; file_size as usize];
            let bytes_read = unsafe {
                OH_ResourceManager_ReadRawFile(
                    raw_file,
                    buffer.as_mut_ptr() as *mut c_void,
                    file_size as usize,
                )
            };

            // Close the file
            unsafe { OH_ResourceManager_CloseRawFile(raw_file) };

            if bytes_read != file_size as i32 {
                return Err(Error::not_found(format!(
                    "Failed to read complete asset '{}': expected {} bytes, got {} bytes",
                    path, file_size, bytes_read
                )));
            }

            // Truncate buffer to actual bytes read
            buffer.truncate(bytes_read as usize);
            Ok(Box::new(Cursor::new(buffer)))
        } else {
            Err(Error::not_found(format!(
                "Asset '{}' not found or ResourceManager not available",
                path
            )))
        }
    }

    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        // Collect all files recursively from the directory
        let files = self.collect_files_recursively(asset_dir);
        Box::new(files.into_iter())
    }

    fn app_data_dir(&self) -> PathBuf {
        PathBuf::from(&self.data_dir)
    }

    fn app_cache_dir(&self) -> PathBuf {
        PathBuf::from(&self.cache_dir)
    }

    fn get_app_identifier(&self) -> Result<String, Error> {
        unsafe {
            let element = ffi::OH_NativeBundle_GetMainElementName();

            let bundle_ptr = element.bundleName;
            let module_ptr = element.moduleName;
            let ability_ptr = element.abilityName;

            // Copy out the bundle name first.
            let identifier_res = if bundle_ptr.is_null() {
                Err(Error::internal(
                    "Failed to get main element name: bundleName is null".to_string(),
                ))
            } else {
                Ok(CStr::from_ptr(bundle_ptr).to_string_lossy().into_owned())
            };

            // Free any allocated strings to avoid leaks.
            if !bundle_ptr.is_null() {
                free(bundle_ptr as *mut _);
            }
            if !module_ptr.is_null() {
                free(module_ptr as *mut _);
            }
            if !ability_ptr.is_null() {
                free(ability_ptr as *mut _);
            }

            identifier_res
        }
    }

    fn get_system_locale(&self) -> &str {
        crate::traits::app_runtime::first_language(&self.languages)
    }

    fn preferred_languages(&self) -> Vec<String> {
        crate::traits::app_runtime::split_languages(&self.languages)
    }

    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error> {
        let session = request.session_id.to_string();
        let open_mode = (request.open_mode as i32).to_string();
        let mode_payload = if request.open_mode == crate::traits::app_runtime::LxAppOpenMode::Sheet
        {
            request.sheet.unwrap_or_default().to_wire_json()
        } else {
            request.panel_id.clone()
        };
        lingxia_messaging::arkts::call_arkts(
            "openLxApp",
            &[
                &request.appid,
                &request.webtag,
                &session,
                &open_mode,
                &mode_payload,
            ],
        )
        .map_err(|e| Error::internal(format!("Failed to show lxapp: {}", e)))
    }

    // A live lxapp cannot move between main and the side panel yet.
    fn lxapp_region_moves(&self) -> crate::traits::app_runtime::LxAppRegionMoves {
        crate::traits::app_runtime::LxAppRegionMoves::Unsupported
    }

    // The plan alone drives presentation here; there is no cover to replace.
    fn request_lxapp_main_activation(&self, _appid: &str) {}

    // Not called: region moves here are never `Shell`.
    fn move_lxapp_region(&self, _appid: &str, _to_main: bool, _edge: &str) -> bool {
        false
    }

    fn set_tray_badge(&self, _text: &str) -> Result<bool, Error> {
        Err(Error::not_supported("tray on HarmonyOS".to_string()))
    }

    fn set_tray_icon(&self, _icon: &str) -> Result<(), Error> {
        Err(Error::not_supported("tray on HarmonyOS".to_string()))
    }

    fn set_tray_title(&self, _text: &str) -> Result<(), Error> {
        Err(Error::not_supported("tray on HarmonyOS".to_string()))
    }

    fn set_tray_menu(
        &self,
        _items: &[crate::traits::app_runtime::TrayMenuItem],
    ) -> Result<(), Error> {
        Err(Error::not_supported("tray on HarmonyOS".to_string()))
    }

    fn set_tray_visible(&self, _visible: bool) -> Result<(), Error> {
        Err(Error::not_supported("tray on HarmonyOS".to_string()))
    }

    fn set_tray_click_intercept(&self, _intercept: bool) -> Result<(), Error> {
        Err(Error::not_supported("tray on HarmonyOS".to_string()))
    }

    fn set_shell_sidebar_actions(
        &self,
        _items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error> {
        Err(Error::not_supported(
            "shell sidebar on HarmonyOS".to_string(),
        ))
    }

    fn set_shell_pins(&self, _items: &[lingxia_shell::ShellPin]) -> Result<(), Error> {
        Err(Error::not_supported("shell pins on HarmonyOS".to_string()))
    }

    fn set_control_session_indicator(&self, _active: bool) -> Result<(), Error> {
        Err(Error::not_supported(
            "control session indicator on HarmonyOS".to_string(),
        ))
    }

    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        Err(Error::not_supported("autostart on HarmonyOS".to_string()))
    }

    fn autostart_set_enabled(&self, _enabled: bool) -> Result<(), Error> {
        Err(Error::not_supported("autostart on HarmonyOS".to_string()))
    }

    async fn show_banner(
        &self,
        _request: &crate::traits::app_runtime::DesktopBannerShow,
        _source: Option<&crate::traits::app_runtime::DesktopBannerSource>,
    ) -> Result<crate::traits::app_runtime::DesktopBannerPending, Error> {
        Err(Error::not_supported(
            "desktop banner on HarmonyOS".to_string(),
        ))
    }

    fn dismiss_banner(&self, _id: &str) -> Result<(), Error> {
        Err(Error::not_supported(
            "desktop banner on HarmonyOS".to_string(),
        ))
    }

    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error> {
        let session = session_id.to_string();
        lingxia_messaging::arkts::call_arkts("closeLxApp", &[&appid, &session])
            .map_err(|e| Error::internal(format!("Failed to hide lxapp: {}", e)))
    }

    fn exit(&self) -> Result<(), Error> {
        lingxia_messaging::arkts::call_arkts("exitApp", &[])
            .map_err(|e| Error::internal(format!("Failed to exit app: {}", e)))
    }

    async fn show_notification(
        &self,
        request: &crate::traits::app_runtime::LocalNotificationShow,
    ) -> Result<crate::traits::app_runtime::LocalNotificationStatus, Error> {
        let request = request.clone();
        crate::rt::blocking(move || {
            let deliver_at = request.deliver_at_ms.unwrap_or(0).to_string();
            // `silent` has no counterpart here: the slot decides sound.
            let status = notification_call(
                "notificationShow",
                &[
                    &request.id,
                    &request.title,
                    &request.body,
                    &request.activation_token,
                    &deliver_at,
                ],
            )?;
            crate::traits::app_runtime::LocalNotificationStatus::from_native(&status)
                .ok_or_else(|| Error::internal(format!("unexpected show status: {status}")))
        })
        .await
    }

    fn set_app_badge(&self, text: &str) -> Result<bool, Error> {
        // The home-screen badge takes a count; Logic rejected anything else.
        notification_call("setAppBadge", &[text]).map(|_| true)
    }

    async fn cancel_notification(&self, id: &str) -> Result<(), Error> {
        let id = id.to_string();
        crate::rt::blocking(move || notification_call("notificationCancel", &[&id]).map(|_| ()))
            .await
    }

    async fn cancel_all_notifications(&self) -> Result<(), Error> {
        crate::rt::blocking(move || notification_call("notificationCancelAll", &[]).map(|_| ()))
            .await
    }

    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: crate::traits::app_runtime::AnimationType,
    ) -> Result<(), Error> {
        let anim_type_int = animation_type as i32;
        lingxia_messaging::arkts::call_arkts(
            "navigate",
            &[&appid, &webtag, &anim_type_int.to_string()],
        )
        .map_err(|_| {
            Error::internal(format!(
                "Failed to navigate: webtag={}, animation_type={:?}",
                webtag, animation_type
            ))
        })
    }

}

impl crate::traits::links::Links for Platform {
    async fn open_url(
        &self,
        req: crate::traits::links::OpenUrlRequest,
    ) -> Result<crate::traits::links::Opened, Error> {
        use crate::traits::links::{OpenUrlTarget, Opened};
        let target_str = match req.target {
            OpenUrlTarget::External => {
                #[cfg(feature = "dev")]
                if let Some(result) = crate::system_answer::try_open_external(&req) {
                    return result.map(|()| Opened::External);
                }
                let url = req.url;
                crate::rt::native_call(|callback_id| {
                    lingxia_messaging::arkts::call_arkts(
                        "openExternal",
                        &[&url, &callback_id.to_string()],
                    )
                    .map_err(|e| Error::internal(format!("Failed to open url: {e}")))
                })
                .await?;
                return Ok(Opened::External);
            }
            OpenUrlTarget::SelfTarget => "self",
            OpenUrlTarget::NewBrowserTab => "new_browser_tab",
            OpenUrlTarget::AsideBrowser => "aside",
        };
        let owner_session = req.owner_session_id.to_string();
        let tab = crate::rt::native_call(|callback_id| {
            lingxia_messaging::arkts::call_arkts(
                "launchWithUrl",
                &[
                    &req.url,
                    target_str,
                    &req.owner_appid,
                    &owner_session,
                    &callback_id.to_string(),
                ],
            )
            .map_err(|e| Error::internal(format!("Failed to open url: {}", e)))
        })
        .await?;
        // An empty answer: the browser is off and the URL went to the OS.
        Ok(if tab.is_empty() {
            Opened::External
        } else {
            Opened::InApp { tab: Some(tab) }
        })
    }

    async fn close_tab(&self, tab_id: &str) -> Result<(), Error> {
        let tab_id = tab_id.to_string();
        crate::rt::native_call(|callback_id| {
            lingxia_messaging::arkts::call_arkts(
                "closeBrowserTab",
                &[&tab_id, &callback_id.to_string()],
            )
            .map_err(|e| Error::internal(format!("Failed to close browser tab: {e}")))
        })
        .await
        .map(drop)
    }

    async fn activate_tab(&self, tab_id: &str) -> Result<(), Error> {
        let tab_id = tab_id.to_string();
        crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            lingxia_messaging::arkts::call_arkts("activateBrowserTab", &[&tab_id, &callback_id])
                .map_err(|e| Error::internal(format!("Failed to activate browser tab: {e}")))
        })
        .await
        .map(drop)
    }
}

impl crate::traits::share::Share for Platform {
    async fn share(
        &self,
        request: crate::traits::share::ShareRequest,
    ) -> Result<crate::traits::share::ShareOutcome, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_share(&request) {
            return result;
        }
        let files_json = serde_json::to_string(&request.files)
            .map_err(|e| Error::internal(format!("Failed to serialize share files: {e}")))?;

        let payload = crate::rt::native_call(|callback_id| {
            let callback_id = callback_id.to_string();
            lingxia_messaging::arkts::call_arkts(
                "share",
                &[
                    request.title.as_deref().unwrap_or_default(),
                    request.text.as_deref().unwrap_or_default(),
                    request.url.as_deref().unwrap_or_default(),
                    &files_json,
                    &callback_id,
                ],
            )
            .map_err(|e| Error::internal(format!("Failed to share: {e}")))
        })
        .await?;
        if payload.trim().is_empty() {
            return Ok(crate::traits::share::ShareOutcome::Unknown);
        }
        crate::traits::share::ShareOutcome::from_native(&payload)
            .map_err(|e| Error::internal(format!("Failed to parse share result: {e}")))
    }
}

#[allow(non_camel_case_types)]
pub(super) mod ffi {
    use std::os::raw::{c_char, c_int};

    #[repr(C)]
    pub struct OH_MediaAssetManager {
        _private: [u8; 0],
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    pub struct MediaLibrary_RequestId {
        pub request_id: [c_char; 37],
    }

    pub type MediaLibrary_ErrorCode = c_int;

    pub const MEDIA_LIBRARY_OK: MediaLibrary_ErrorCode = 0;

    pub const MEDIA_LIBRARY_HIGH_QUALITY_MODE: c_int = 1;

    #[allow(non_snake_case)]
    #[repr(C)]
    #[derive(Copy, Clone)]
    pub struct MediaLibrary_RequestOptions {
        pub deliveryMode: c_int,
    }

    pub type OH_MediaLibrary_OnDataPrepared =
        Option<unsafe extern "C" fn(result: c_int, request_id: MediaLibrary_RequestId)>;

    #[link(name = "media_asset_manager")]
    unsafe extern "C" {
        pub fn OH_MediaAssetManager_Create() -> *mut OH_MediaAssetManager;

        pub fn OH_MediaAssetManager_RequestImageForPath(
            manager: *mut OH_MediaAssetManager,
            uri: *const c_char,
            requestOptions: MediaLibrary_RequestOptions,
            destPath: *const c_char,
            callback: OH_MediaLibrary_OnDataPrepared,
        ) -> MediaLibrary_RequestId;

        pub fn OH_MediaAssetManager_RequestVideoForPath(
            manager: *mut OH_MediaAssetManager,
            uri: *const c_char,
            requestOptions: MediaLibrary_RequestOptions,
            destPath: *const c_char,
            callback: OH_MediaLibrary_OnDataPrepared,
        ) -> MediaLibrary_RequestId;

        pub fn OH_MediaAssetManager_Release(
            manager: *mut OH_MediaAssetManager,
        ) -> MediaLibrary_ErrorCode;
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    pub struct OH_NativeBundle_ElementName {
        pub bundleName: *mut c_char,
        pub moduleName: *mut c_char,
        pub abilityName: *mut c_char,
    }

    #[link(name = "bundle_ndk.z")]
    unsafe extern "C" {
        pub fn OH_NativeBundle_GetMainElementName() -> OH_NativeBundle_ElementName;
    }
}

/// ArkTS answers through the callback once the system has: a word,
/// `unsupported:<why>`, or `error:<why>`. Returning before that would report
/// work that never happened.
fn notification_call(name: &'static str, args: &[&str]) -> Result<String, Error> {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let word =
        tokio::runtime::Handle::current().block_on(crate::rt::native_call(move |callback_id| {
            let callback_id = callback_id.to_string();
            let mut call: Vec<&str> = vec![&callback_id];
            call.extend(args.iter().map(String::as_str));
            lingxia_messaging::arkts::call_arkts(name, &call)
                .map_err(|e| Error::internal(format!("{name} failed: {e}")))
        }))?;
    if let Some(why) = word.strip_prefix("unsupported:") {
        return Err(Error::not_supported(why.to_string()));
    }
    match word.strip_prefix("error:") {
        Some(why) => Err(Error::internal(why.to_string())),
        None => Ok(word),
    }
}

use crate::traits::capabilities::{
    BadgeCapabilities, Capabilities, HandheldCapabilities, HostCapabilities, Os, PermissionKinds,
    PickerCapabilities,
};

impl HostCapabilities for Platform {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: Os::Harmony,
            desktop: None,
            handheld: Some(HandheldCapabilities {
                haptics: true,
                save_to_photo_library: true,
                immersive_tabbar_inset: 72.0,
            }),
            badge: BadgeCapabilities {
                app_icon: true,
                app_icon_text: false,
                tray: false,
            },
            permissions: PermissionKinds {
                location: true,
                camera: true,
                photos: true,
            },
            // No system folder picker.
            pickers: PickerCapabilities {
                directory: false,
                camera: true,
            },
            tabs: crate::traits::capabilities::TabControl::Named,
            pseudo_console: false,
        }
    }
}

use crate::traits::permissions::{PermissionKind, PermissionState, Permissions};

impl Permissions for Platform {
    async fn notification_permission(&self) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || notification_call("notificationPermission", &[])).await?;
        PermissionState::from_native(&word)
    }

    async fn request_notification_permission(&self) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || notification_call("notificationRequestPermission", &[]))
                .await?;
        PermissionState::from_native(&word)
    }

    async fn permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || notification_call("devicePermission", &[kind.as_str()]))
                .await?;
        PermissionState::from_native(&word)
    }

    async fn request_permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        let word = crate::rt::blocking(move || {
            notification_call("deviceRequestPermission", &[kind.as_str()])
        })
        .await?;
        PermissionState::from_native(&word)
    }
}
