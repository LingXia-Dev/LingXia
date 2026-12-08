use super::with_env;
use crate::AssetFileEntry;
use crate::traits::app_runtime::AppRuntime;
use crate::traits::app_runtime::ShowLxApp;
use jni::objects::{Global, JClass, JObject, JString, JValue};
use jni::sys::jobject;
use jni::{Env, jni_sig, jni_str};
use lingxia_error::Error;
use std::ffi::CString;
use std::io::{Read, Result as IoResult};
use std::path::{Path, PathBuf};

// Platform for Android
pub struct Platform {
    asset_manager: *mut ndk_sys::AAssetManager,
    java_asset_manager: Global<JObject<'static>>,
    data_dir: String,
    cache_dir: String,
    /// Preferred languages, `,`-joined, most preferred first.
    languages: String,
}

impl Clone for Platform {
    fn clone(&self) -> Self {
        let java_asset_manager = with_env(
            |env| -> Result<Global<JObject<'static>>, Box<dyn std::error::Error>> {
                Ok(env.new_global_ref(self.java_asset_manager.as_ref())?)
            },
        )
        .expect("Failed to clone Platform java_asset_manager");

        Platform {
            asset_manager: self.asset_manager,
            java_asset_manager,
            data_dir: self.data_dir.clone(),
            cache_dir: self.cache_dir.clone(),
            languages: self.languages.clone(),
        }
    }
}

unsafe impl Send for Platform {}
unsafe impl Sync for Platform {}

fn android_installed_from_store() -> bool {
    let Ok(update_manager_class) = super::get_cached_class(super::CachedClass::UpdateManager)
    else {
        return false;
    };
    with_env(|env| -> Result<bool, Error> {
        let result = env.call_static_method(
            update_manager_class,
            jni_str!("installedFromStore"),
            jni_sig!("()Z"),
            &[],
        )?;
        Ok(result.z()?)
    })
    .unwrap_or(false)
}

fn android_update_manager_bool(open_store: bool, info_json: &str) -> Result<bool, Error> {
    let update_manager_class: &JClass = super::get_cached_class(super::CachedClass::UpdateManager)
        .map_err(|e| Error::internal(e.to_string()))?;
    with_env(|env| -> Result<bool, Error> {
        let info_jstring = env.new_string(info_json)?;
        let result = if open_store {
            env.call_static_method(
                update_manager_class,
                jni_str!("openUpdateStore"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&info_jstring)],
            )?
        } else {
            env.call_static_method(
                update_manager_class,
                jni_str!("presentStoreUpdate"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&info_jstring)],
            )?
        };
        Ok(result.z()?)
    })
    .map_err(|e| Error::internal(format!("Failed to call UpdateManager: {e}")))
}

impl crate::traits::update::StoreUpdate for Platform {
    async fn open_store_listing(
        &self,
        update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<(), Error> {
        if android_update_manager_bool(true, &update.to_native_json())? {
            Ok(())
        } else {
            Err(Error::internal("the store listing did not open"))
        }
    }

    async fn present_store_prompt(
        &self,
        update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<crate::traits::update::StorePrompt, Error> {
        if android_update_manager_bool(false, &update.to_native_json())? {
            Ok(crate::traits::update::StorePrompt::Shown)
        } else {
            Err(Error::internal("the store update prompt was not shown"))
        }
    }
}

impl crate::traits::update::UpdateService for Platform {
    fn self_update_supported(&self) -> bool {
        // Android can install via PackageInstaller when the channel is direct.
        true
    }

    fn installed_from_store(&self) -> bool {
        android_installed_from_store()
    }

    fn install_update(&self, apk_path: &Path, info_json: &str) -> Result<(), Error> {
        let update_manager_class: &JClass =
            super::get_cached_class(super::CachedClass::UpdateManager)
                .map_err(|e| Error::internal(e.to_string()))?;

        with_env(|env| -> Result<(), Error> {
            let path_str = apk_path
                .to_str()
                .ok_or_else(|| Error::internal("Invalid APK path".to_string()))?;
            let path_jstring = env.new_string(path_str)?;
            let info_jstring = env.new_string(info_json)?;

            let result = env.call_static_method(
                update_manager_class,
                jni_str!("installUpdate"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
                &[JValue::Object(&path_jstring), JValue::Object(&info_jstring)],
            )?;
            if !result.z()? {
                return Err(Error::internal("installUpdate returned false".to_string()));
            }
            Ok(())
        })
        .map_err(|e| Error::internal(format!("Failed to install update: {}", e)))
    }
}

/// Reader for a single asset file
struct AssetReader {
    asset: *mut ndk_sys::AAsset,
}

impl Read for AssetReader {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        let read =
            unsafe { ndk_sys::AAsset_read(self.asset, buf.as_mut_ptr() as *mut _, buf.len()) };
        if read < 0 {
            Err(std::io::Error::other("AAsset_read failed"))
        } else {
            Ok(read as usize)
        }
    }
}

impl Drop for AssetReader {
    fn drop(&mut self) {
        unsafe { ndk_sys::AAsset_close(self.asset) };
    }
}

// Using Java AssetManager.list() via JNI for directory listing because the NDK's
// AAssetManager_openDir and AAssetDir_getNextFileName have shown inconsistent behavior
// in listing subdirectories or distinguishing files from directories reliably across
// all scenarios in this project. The Java API is generally more robust for listing.
// NDK AAssetManager_open() is still used for reading files once paths are known.
struct RecursiveAssetIterator<'a> {
    app: &'a Platform,
    // Stack of directory paths (relative to asset root) to visit.
    dir_stack: Vec<String>,
    // Queue of discovered file paths (full paths) ready to be yielded.
    file_queue: Vec<String>,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> RecursiveAssetIterator<'a> {
    fn new(app: &'a Platform, initial_path: &str) -> Self {
        RecursiveAssetIterator {
            app,
            dir_stack: vec![initial_path.to_string()],
            file_queue: Vec::new(),
            _marker: std::marker::PhantomData,
        }
    }

    // Helper function to simplify error handling for JNI operations
    fn handle_jni_error<T>(result: Result<T, jni::errors::Error>, path: &str) -> Result<T, Error> {
        result.map_err(|e| {
            Error::internal(format!("JNI operation failed for path '{}': {:?}", path, e))
        })
    }

    fn list_via_jni(&self, path_to_list: &str) -> Result<Option<Vec<String>>, Error> {
        with_env(|env| -> Result<Option<Vec<String>>, Error> {
            let path_jstring = Self::handle_jni_error(env.new_string(path_to_list), path_to_list)?;

            let java_am_obj = self.app.java_asset_manager.as_ref();
            let jvalue = Self::handle_jni_error(
                env.call_method(
                    java_am_obj,
                    jni_str!("list"),
                    jni_sig!("(Ljava/lang/String;)[Ljava/lang/String;"),
                    &[JValue::from(&path_jstring)],
                ),
                path_to_list,
            )?;

            if env.exception_check() {
                env.exception_clear();
                Ok(None)
            } else {
                let jobject_array = Self::handle_jni_error(jvalue.l(), path_to_list)?;

                if jobject_array.is_null() {
                    Ok(None)
                } else {
                    let jobject_array = unsafe {
                        jni::objects::JObjectArray::<JObject>::from_raw(
                            env,
                            jobject_array.into_raw() as _,
                        )
                    };
                    let array_len = jobject_array.len(env)?;

                    if array_len == 0 {
                        return Ok(Some(Vec::new()));
                    }

                    let mut entries = Vec::with_capacity(array_len);
                    for i in 0..array_len {
                        let entry_str = env.with_local_frame(1, |env| {
                            let entry_jobject: JObject = jobject_array.get_element(env, i)?;
                            let entry_jstring_wrapper = unsafe {
                                jni::objects::JString::from_raw(env, entry_jobject.into_raw() as _)
                            };
                            Self::handle_jni_error(
                                entry_jstring_wrapper.try_to_string(env),
                                path_to_list,
                            )
                        })?;
                        entries.push(entry_str);
                    }
                    Ok(Some(entries))
                }
            }
        })
        .map_err(|e| Error::internal(format!("Failed to get JNIEnv: {}", e)))
    }
}

impl<'a> Iterator for RecursiveAssetIterator<'a> {
    type Item = Result<AssetFileEntry<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(file_path_to_yield) = self.file_queue.pop() {
                let c_path = match CString::new(file_path_to_yield.clone()) {
                    Ok(c) => c,
                    Err(e) => {
                        return Some(Err(Error::internal(format!(
                            "Invalid CString for asset path '{}': {}",
                            file_path_to_yield, e
                        ))));
                    }
                };
                unsafe {
                    let asset_ptr = ndk_sys::AAssetManager_open(
                        self.app.asset_manager,
                        c_path.as_ptr(),
                        ndk_sys::AASSET_MODE_STREAMING as i32,
                    );
                    if asset_ptr.is_null() {
                        return Some(Err(Error::internal(format!(
                            "Asset '{}' was in file_queue, but NDK AAssetManager_open failed.",
                            file_path_to_yield
                        ))));
                    }
                    let reader = AssetReader { asset: asset_ptr };
                    return Some(Ok(AssetFileEntry {
                        path: file_path_to_yield,
                        reader: Box::new(reader),
                    }));
                }
            }

            {
                let dir_to_scan = self.dir_stack.pop()?;
                match self.list_via_jni(&dir_to_scan) {
                    Ok(Some(child_entry_names)) => {
                        let mut discovered_files_in_this_scan = Vec::new();
                        for child_name in child_entry_names {
                            let full_child_path = if dir_to_scan.is_empty() {
                                child_name
                            } else {
                                format!("{}/{}", dir_to_scan, child_name)
                            };

                            let c_full_child_path = match CString::new(full_child_path.clone()) {
                                Ok(c) => c,
                                Err(_e) => continue,
                            };
                            let asset_ptr_check = unsafe {
                                ndk_sys::AAssetManager_open(
                                    self.app.asset_manager,
                                    c_full_child_path.as_ptr(),
                                    ndk_sys::AASSET_MODE_STREAMING as i32,
                                )
                            };

                            if !asset_ptr_check.is_null() {
                                unsafe { ndk_sys::AAsset_close(asset_ptr_check) };
                                discovered_files_in_this_scan.push(full_child_path);
                            } else {
                                self.dir_stack.push(full_child_path);
                            }
                        }
                        discovered_files_in_this_scan.reverse();
                        self.file_queue.append(&mut discovered_files_in_this_scan);
                        continue;
                    }
                    Ok(None) => continue,
                    Err(e) => return Some(Err(e)),
                }
            }
        }
    }
}

impl Platform {
    /// # Safety
    /// Caller must ensure `java_asset_manager_obj` is a valid `android.content.res.AssetManager`
    /// and `java_application_context_obj` is a valid `android.content.Context`.
    pub unsafe fn from_java(
        jni_env: &mut Env,
        java_asset_manager_obj: jobject,
        java_application_context_obj: jobject,
        data_dir: String,
        cache_dir: String,
        languages: String,
    ) -> Result<Self, String> {
        // Get the native asset manager pointer from the Java AssetManager
        let asset_manager_ptr = unsafe {
            ndk_sys::AAssetManager_fromJava(
                jni_env.get_raw() as *mut _,
                java_asset_manager_obj as *mut _,
            )
        };

        if asset_manager_ptr.is_null() {
            return Err("Failed to get native AssetManager".to_string());
        }

        // Create a global reference to the Java AssetManager for later use
        let java_asset_manager = jni_env
            .new_global_ref(unsafe { JObject::from_raw(jni_env, java_asset_manager_obj) })
            .map_err(|e| format!("Failed to create global reference: {:?}", e))?;

        // Register the host application context so platform APIs that need a
        // Context (display metrics, Settings.Secure, resources) can resolve
        // it without going through the lxapp business layer.
        let application_context =
            unsafe { JObject::from_raw(jni_env, java_application_context_obj) };
        if application_context.is_null() {
            return Err("Application context is null".to_string());
        }
        super::set_application_context(jni_env, &application_context)?;

        Ok(Platform {
            asset_manager: asset_manager_ptr,
            java_asset_manager,
            data_dir,
            cache_dir,
            languages,
        })
    }

    fn resolve_app_identifier(jni_env: &mut Env) -> Result<String, Error> {
        let context = super::application_context(jni_env).ok_or_else(|| {
            Error::internal(
                "Application context not registered via set_application_context".to_string(),
            )
        })?;

        let package_obj = jni_env
            .call_method(
                context,
                jni_str!("getPackageName"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )
            .and_then(|val| val.l())
            .map_err(|e| Error::internal(format!("Failed to get package name: {:?}", e)))?;
        if package_obj.is_null() {
            return Err(Error::internal("Package name is null".to_string()));
        }

        let package_jstring = unsafe { JString::from_raw(jni_env, package_obj.into_raw() as _) };
        let package_name = package_jstring
            .try_to_string(jni_env)
            .map_err(|e| Error::internal(format!("Failed to read package name: {:?}", e)))?;

        Ok(package_name)
    }
}

impl AppRuntime for Platform {
    /// Read asset file from platform-specific location as a streaming reader
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        unsafe {
            // Convert path to CString to ensure proper null-termination
            let c_path = std::ffi::CString::new(path)
                .map_err(|e| Error::internal(format!("Invalid path: {}", e)))?;

            let asset = ndk_sys::AAssetManager_open(
                self.asset_manager,
                c_path.as_ptr(),
                ndk_sys::AASSET_MODE_STREAMING as i32,
            );

            if asset.is_null() {
                return Err(Error::not_found(format!("Failed to open asset: {}", path)));
            }

            // Return a reader instead of reading the entire asset into memory
            Ok(Box::new(AssetReader { asset }))
        }
    }

    /// Iterate over files in an asset directory
    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        Box::new(RecursiveAssetIterator::new(self, asset_dir))
    }

    /// Get data directory path
    fn app_data_dir(&self) -> PathBuf {
        PathBuf::from(&self.data_dir)
    }

    /// Get cache directory path
    fn app_cache_dir(&self) -> PathBuf {
        PathBuf::from(&self.cache_dir)
    }

    fn get_app_identifier(&self) -> Result<String, Error> {
        with_env(Platform::resolve_app_identifier)
            .map_err(|e| Error::internal(format!("Failed to get app identifier: {}", e)))
    }

    fn get_system_locale(&self) -> &str {
        crate::traits::app_runtime::first_language(&self.languages)
    }

    fn preferred_languages(&self) -> Vec<String> {
        crate::traits::app_runtime::split_languages(&self.languages)
    }

    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error> {
        let ShowLxApp {
            appid,
            webtag,
            session_id,
            open_mode,
            panel_id,
            sheet,
            ..
        } = request;
        let mode_payload = if open_mode == crate::traits::app_runtime::LxAppOpenMode::Sheet {
            sheet.unwrap_or_default().to_wire_json()
        } else {
            panel_id
        };
        let bridge_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|e| Error::internal(e.to_string()))?;
        with_env(|env| -> Result<(), Error> {
            let appid_jstring = env.new_string(&appid)?;
            let webtag_jstring = env.new_string(&webtag)?;
            let panel_jstring = env.new_string(&mode_payload)?;

            env.call_static_method(
                bridge_class,
                jni_str!("show"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;JILjava/lang/String;)V"),
                &[
                    JValue::Object(&appid_jstring),
                    JValue::Object(&webtag_jstring),
                    JValue::Long(session_id as i64),
                    JValue::Int(open_mode as i32),
                    JValue::Object(&panel_jstring),
                ],
            )?;
            Ok(())
        })
        .map_err(|e| Error::internal(format!("Failed to show lxapp: {}", e)))
    }

    fn lxapp_region_moves(&self) -> crate::traits::app_runtime::LxAppRegionMoves {
        crate::traits::app_runtime::LxAppRegionMoves::FromPlan
    }

    // The plan alone drives presentation here; there is no cover to replace.
    fn request_lxapp_main_activation(&self, _appid: &str) {}

    // Not called: region moves here are never `Shell`.
    fn move_lxapp_region(&self, _appid: &str, _to_main: bool, _edge: &str) -> bool {
        false
    }

    fn set_tray_badge(&self, _text: &str) -> Result<bool, Error> {
        Err(Error::not_supported("tray on Android".to_string()))
    }

    fn set_tray_icon(&self, _icon: &str) -> Result<(), Error> {
        Err(Error::not_supported("tray on Android".to_string()))
    }

    fn set_tray_title(&self, _text: &str) -> Result<(), Error> {
        Err(Error::not_supported("tray on Android".to_string()))
    }

    fn set_tray_menu(
        &self,
        _items: &[crate::traits::app_runtime::TrayMenuItem],
    ) -> Result<(), Error> {
        Err(Error::not_supported("tray on Android".to_string()))
    }

    fn set_tray_visible(&self, _visible: bool) -> Result<(), Error> {
        Err(Error::not_supported("tray on Android".to_string()))
    }

    fn set_tray_click_intercept(&self, _intercept: bool) -> Result<(), Error> {
        Err(Error::not_supported("tray on Android".to_string()))
    }

    fn set_shell_sidebar_actions(
        &self,
        _items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error> {
        Err(Error::not_supported("shell sidebar on Android".to_string()))
    }

    fn set_shell_pins(&self, _items: &[lingxia_shell::ShellPin]) -> Result<(), Error> {
        Err(Error::not_supported("shell pins on Android".to_string()))
    }

    fn set_control_session_indicator(&self, _active: bool) -> Result<(), Error> {
        Err(Error::not_supported(
            "control session indicator on Android".to_string(),
        ))
    }

    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        Err(Error::not_supported("autostart on Android".to_string()))
    }

    fn autostart_set_enabled(&self, _enabled: bool) -> Result<(), Error> {
        Err(Error::not_supported("autostart on Android".to_string()))
    }

    fn banner_show(
        &self,
        _request: &crate::traits::app_runtime::DesktopBannerShow,
    ) -> Result<crate::traits::app_runtime::DesktopBannerOutcome, Error> {
        Err(Error::not_supported(
            "desktop banner on Android".to_string(),
        ))
    }

    fn banner_enqueue(
        &self,
        _request: &crate::traits::app_runtime::DesktopBannerShow,
    ) -> Result<crate::traits::app_runtime::DesktopBannerPending, Error> {
        Err(Error::not_supported(
            "desktop banner on Android".to_string(),
        ))
    }

    fn banner_enqueue_from(
        &self,
        _request: &crate::traits::app_runtime::DesktopBannerShow,
        _source: &crate::traits::app_runtime::DesktopBannerSource,
    ) -> Result<crate::traits::app_runtime::DesktopBannerPending, Error> {
        Err(Error::not_supported(
            "desktop banner on Android".to_string(),
        ))
    }

    fn banner_dismiss(&self, _id: &str) -> Result<(), Error> {
        Err(Error::not_supported(
            "desktop banner on Android".to_string(),
        ))
    }

    // No cross-vendor launcher badge: launchers count notifications.
    fn set_app_badge(&self, _text: &str) -> Result<bool, Error> {
        Err(Error::not_supported("app badge on Android".to_string()))
    }

    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error> {
        let bridge_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|e| Error::internal(e.to_string()))?;
        with_env(|env| -> Result<(), Error> {
            let appid_jstring = env.new_string(&appid)?;
            env.call_static_method(
                bridge_class,
                jni_str!("close"),
                jni_sig!("(Ljava/lang/String;J)V"),
                &[
                    JValue::Object(&appid_jstring),
                    JValue::Long(session_id as i64),
                ],
            )?;
            Ok(())
        })
        .map_err(|e| Error::internal(format!("Failed to hide lxapp: {}", e)))
    }

    fn exit(&self) -> Result<(), Error> {
        let host_class: &JClass = super::get_cached_class(super::CachedClass::Lingxia)
            .map_err(|e| Error::internal(e.to_string()))?;
        with_env(|env| -> Result<(), Error> {
            let result =
                env.call_static_method(host_class, jni_str!("exitApp"), jni_sig!("()Z"), &[])?;
            if !result.z()? {
                return Err(Error::internal("exitApp returned false".to_string()));
            }
            Ok(())
        })
        .map_err(|e| Error::internal(format!("Failed to exit app: {}", e)))
    }

    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: crate::traits::app_runtime::AnimationType,
    ) -> Result<(), Error> {
        let bridge_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|e| Error::internal(e.to_string()))?;

        with_env(|env| -> Result<(), Error> {
            let appid_jstring = env.new_string(&appid)?;
            let webtag_jstring = env.new_string(&webtag)?;
            let anim_type_int = animation_type as i32;

            let result = env.call_static_method(
                bridge_class,
                jni_str!("navigate"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;I)Z"),
                &[
                    JValue::Object(&appid_jstring),
                    JValue::Object(&webtag_jstring),
                    JValue::Int(anim_type_int),
                ],
            )?;
            if !result.z()? {
                return Err(Error::internal(format!(
                    "Navigation returned false: appid={}, webtag={}, animation_type={:?}",
                    appid, webtag, animation_type
                )));
            }
            Ok(())
        })
        .map_err(|_| {
            Error::internal(format!(
                "Failed to navigate: appid={}, webtag={}, animation_type={:?}",
                appid, webtag, animation_type
            ))
        })
    }

    fn open_url(
        &self,
        req: crate::traits::app_runtime::OpenUrlRequest,
    ) -> Result<crate::traits::app_runtime::OpenUrlResult, Error> {
        let host_class: &JClass = super::get_cached_class(super::CachedClass::Lingxia)
            .map_err(|e| Error::internal(e.to_string()))?;

        let target_str = match req.target {
            crate::traits::app_runtime::OpenUrlTarget::SelfTarget => "self",
            crate::traits::app_runtime::OpenUrlTarget::NewBrowserTab => "new_browser_tab",
            crate::traits::app_runtime::OpenUrlTarget::AsideBrowser => "aside",
            _ => "external",
        };

        with_env(
            |env| -> Result<crate::traits::app_runtime::OpenUrlResult, Error> {
                let url_jstring = env.new_string(req.url)?;
                let target_jstring = env.new_string(target_str)?;
                let owner_appid_jstring = env.new_string(req.owner_appid)?;
                let result = env.call_static_method(
                host_class,
                jni_str!("launchWithUrl"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)Ljava/lang/String;"
                ),
                &[
                    JValue::Object(&url_jstring),
                    JValue::Object(&target_jstring),
                    JValue::Object(&owner_appid_jstring),
                    JValue::Long(req.owner_session_id as i64),
                ],
            )?;
                let tab_obj = result.l()?;
                if tab_obj.is_null() {
                    return Ok(crate::traits::app_runtime::OpenUrlResult { tab_id: None });
                }
                let tab_jstring = unsafe { JString::from_raw(env, tab_obj.into_raw() as _) };
                let tab_id = tab_jstring
                    .try_to_string(env)
                    .map_err(|e| Error::internal(e.to_string()))?;
                Ok(crate::traits::app_runtime::OpenUrlResult {
                    tab_id: (!tab_id.is_empty()).then_some(tab_id),
                })
            },
        )
        .map_err(|e| Error::internal(format!("Failed to open_url: {}", e)))
    }

    fn close_browser_tab(&self, tab_id: &str) -> Result<(), Error> {
        let host_class: &JClass = super::get_cached_class(super::CachedClass::Lingxia)
            .map_err(|e| Error::internal(e.to_string()))?;
        with_env(|env| -> Result<(), Error> {
            let tab_jstring = env.new_string(tab_id)?;
            let result = env.call_static_method(
                host_class,
                jni_str!("closeBrowserTab"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&tab_jstring)],
            )?;
            if result.z()? {
                Ok(())
            } else {
                Err(Error::internal(format!(
                    "Failed to close browser tab: {tab_id}"
                )))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to close_browser_tab: {}", e)))
    }

    fn notification_show(
        &self,
        request: &crate::traits::app_runtime::LocalNotificationShow,
    ) -> Result<crate::traits::app_runtime::LocalNotificationStatus, Error> {
        with_env(|env| -> Result<_, Error> {
            let class: &JClass = super::get_cached_class(super::CachedClass::LxAppNotification)
                .map_err(|e| Error::internal(e.to_string()))?;
            let id = env.new_string(&request.id)?;
            let title = env.new_string(&request.title)?;
            let body = env.new_string(&request.body)?;
            let token = env.new_string(&request.activation_token)?;
            let result = env.call_static_method(
                class,
                jni_str!("show"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;JZZ)Ljava/lang/String;"
                ),
                &[
                    JValue::Object(&id),
                    JValue::Object(&title),
                    JValue::Object(&body),
                    JValue::Object(&token),
                    JValue::Long(request.deliver_at_ms.unwrap_or(0) as i64),
                    JValue::Bool(request.silent),
                    JValue::Bool(request.post_when_frontmost),
                ],
            )?;
            let status = jstring_from_result(env, result)?;
            if status.is_empty() {
                return Err(Error::internal(notification_last_error(env, class)));
            }
            crate::traits::app_runtime::LocalNotificationStatus::from_native(&status)
                .ok_or_else(|| Error::internal(format!("unexpected show status: {status}")))
        })
        .map_err(|e| Error::internal(format!("Failed to show notification: {e}")))
    }

    fn notification_cancel(&self, id: &str) -> Result<(), Error> {
        with_env(|env| -> Result<(), Error> {
            let class: &JClass = super::get_cached_class(super::CachedClass::LxAppNotification)
                .map_err(|e| Error::internal(e.to_string()))?;
            let id = env.new_string(id)?;
            let result = env.call_static_method(
                class,
                jni_str!("cancel"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&id)],
            )?;
            if result.z()? {
                Ok(())
            } else {
                Err(Error::internal(notification_last_error(env, class)))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to cancel notification: {e}")))
    }

    fn notification_cancel_all(&self) -> Result<(), Error> {
        with_env(|env| -> Result<(), Error> {
            let class: &JClass = super::get_cached_class(super::CachedClass::LxAppNotification)
                .map_err(|e| Error::internal(e.to_string()))?;
            let result =
                env.call_static_method(class, jni_str!("cancelAll"), jni_sig!("()Z"), &[])?;
            if result.z()? {
                Ok(())
            } else {
                Err(Error::internal(notification_last_error(env, class)))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to cancel all notifications: {e}")))
    }

    fn open_external(
        &self,
        req: crate::traits::app_runtime::OpenUrlRequest,
    ) -> crate::traits::PlatformFuture {
        Box::pin(async move {
            #[cfg(feature = "dev")]
            if let Some(result) = crate::system_answer::try_open_external(&req) {
                return result;
            }
            crate::rt::native_call(|callback_id| open_external_impl(&req.url, callback_id))
                .await
                .map(drop)
        })
    }

    fn activate_browser_tab(&self, tab_id: String) -> crate::traits::PlatformFuture {
        Box::pin(async move {
            let host_class: &JClass = super::get_cached_class(super::CachedClass::Lingxia)
                .map_err(|e| Error::internal(e.to_string()))?;
            with_env(|env| -> Result<(), Error> {
                let tab_jstring = env.new_string(&tab_id)?;
                let result = env.call_static_method(
                    host_class,
                    jni_str!("activateBrowserTab"),
                    jni_sig!("(Ljava/lang/String;)Z"),
                    &[JValue::Object(&tab_jstring)],
                )?;
                if result.z()? {
                    Ok(())
                } else {
                    Err(Error::internal(format!(
                        "Failed to activate browser tab: {tab_id}"
                    )))
                }
            })
            .map_err(|e| Error::internal(format!("Failed to activate_browser_tab: {}", e)))
        })
    }
}

impl crate::traits::share::Share for Platform {
    async fn share(
        &self,
        request: crate::traits::share::ShareRequest,
    ) -> Result<crate::traits::share::ShareOutcome, Error> {
        let files_json = serde_json::to_string(&request.files)
            .map_err(|e| Error::internal(format!("Failed to serialize share files: {e}")))?;

        #[cfg(feature = "dev")]
        if let Some(answer) = crate::system_answer::take("share") {
            crate::system_answer::record(
                "share",
                serde_json::json!({
                    "title": request.title,
                    "text": request.text,
                    "url": request.url,
                    "files": request.files,
                }),
            );
            if answer.denied {
                return Err(Error::new(
                    lingxia_error::code::PERMISSION_DENIED,
                    "share permission denied",
                ));
            }
            return Ok(crate::traits::share::ShareOutcome::from_completed(Some(
                !answer.cancel,
            )));
        }

        let payload =
            crate::rt::native_call(|callback_id| share_impl(&request, &files_json, callback_id))
                .await?;
        if payload.trim().is_empty() {
            return Ok(crate::traits::share::ShareOutcome::Unknown);
        }
        crate::traits::share::ShareOutcome::from_native(&payload)
            .map_err(|e| Error::internal(format!("Failed to parse share result: {e}")))
    }
}

fn open_external_impl(url: &str, callback_id: u64) -> Result<(), Error> {
    let host_class: &JClass = super::get_cached_class(super::CachedClass::Lingxia)
        .map_err(|e| Error::internal(e.to_string()))?;
    with_env(|env| -> Result<(), Error> {
        let url = env.new_string(url)?;
        env.call_static_method(
            host_class,
            jni_str!("openExternal"),
            jni_sig!("(Ljava/lang/String;J)V"),
            &[JValue::Object(&url), JValue::Long(callback_id as i64)],
        )?;
        if env.exception_check() {
            env.exception_clear();
            return Err(Error::internal("Android openExternal threw an exception"));
        }
        Ok(())
    })
}

fn share_impl(
    request: &crate::traits::share::ShareRequest,
    files_json: &str,
    callback_id: u64,
) -> Result<(), Error> {
    with_env(|env| -> Result<(), Error> {
        let class: &JClass = super::get_cached_class(super::CachedClass::LxAppShare)
            .map_err(|e| Error::internal(e.to_string()))?;
        let title = env.new_string(request.title.as_deref().unwrap_or_default())?;
        let text = env.new_string(request.text.as_deref().unwrap_or_default())?;
        let url = env.new_string(request.url.as_deref().unwrap_or_default())?;
        let files = env.new_string(files_json)?;

        let result = env.call_static_method(
            class,
            jni_str!("share"),
            jni_sig!(
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)Z"
            ),
            &[
                JValue::Object(&title),
                JValue::Object(&text),
                JValue::Object(&url),
                JValue::Object(&files),
                JValue::Long(callback_id as i64),
            ],
        )?;
        if env.exception_check() {
            env.exception_clear();
            return Err(Error::internal(
                "Android share JNI call threw an exception".to_string(),
            ));
        }
        if !result.z()? {
            return Err(Error::internal("Android share returned false".to_string()));
        }
        Ok(())
    })
    .map_err(|e| Error::internal(format!("Failed to call Android share: {e}")))
}

fn jstring_from_result(env: &mut Env, result: impl JniStringResult) -> Result<String, Error> {
    result.into_string(env)
}

trait JniStringResult {
    fn into_string(self, env: &mut Env) -> Result<String, Error>;
}

impl JniStringResult for jni::objects::JValueOwned<'_> {
    fn into_string(self, env: &mut Env) -> Result<String, Error> {
        let object = self.l().map_err(|e| Error::internal(e.to_string()))?;
        if object.is_null() {
            return Ok(String::new());
        }
        let value = unsafe { JString::from_raw(env, object.into_raw() as _) };
        value
            .try_to_string(env)
            .map_err(|e| Error::internal(e.to_string()))
    }
}

/// `permission` / `requestPermission`: a status word, or empty with the reason
/// left in `takeLastError`.
fn notification_word_call(prompt: bool) -> Result<String, Error> {
    with_env(|env| -> Result<String, Error> {
        let class: &JClass = super::get_cached_class(super::CachedClass::LxAppNotification)
            .map_err(|e| Error::internal(e.to_string()))?;
        let result = if prompt {
            env.call_static_method(
                class,
                jni_str!("requestPermission"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
        } else {
            env.call_static_method(
                class,
                jni_str!("permission"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
        };
        let word = jstring_from_result(env, result)?;
        if word.is_empty() {
            return Err(Error::internal(notification_last_error(env, class)));
        }
        Ok(word)
    })
    .map_err(|e| Error::internal(format!("Failed to read notification permission: {e}")))
}

fn device_permission_word_call(name: &str, prompt: bool) -> Result<String, Error> {
    with_env(|env| -> Result<String, Error> {
        let class: &JClass = super::get_cached_class(super::CachedClass::LxAppNotification)
            .map_err(|e| Error::internal(e.to_string()))?;
        let name_jstring = env.new_string(name)?;
        let method = if prompt {
            jni_str!("deviceRequestPermission")
        } else {
            jni_str!("devicePermission")
        };
        let result = env.call_static_method(
            class,
            method,
            jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
            &[JValue::Object(&name_jstring)],
        )?;
        let word = jstring_from_result(env, result)?;
        if word.is_empty() {
            return Err(Error::internal(notification_last_error(env, class)));
        }
        Ok(word)
    })
    .map_err(|e| Error::internal(format!("Failed to read device permission '{name}': {e}")))
}

fn notification_last_error(env: &mut Env, class: &JClass) -> String {
    env.call_static_method(
        class,
        jni_str!("takeLastError"),
        jni_sig!("()Ljava/lang/String;"),
        &[],
    )
    .ok()
    .and_then(|result| jstring_from_result(env, result).ok())
    .filter(|message| !message.is_empty())
    .unwrap_or_else(|| "notification request failed".into())
}

use crate::traits::capabilities::{
    BadgeCapabilities, Capabilities, HandheldCapabilities, HostCapabilities, Os, PermissionKinds,
    PickerCapabilities,
};

impl HostCapabilities for Platform {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: Os::Android,
            desktop: None,
            handheld: Some(HandheldCapabilities {
                haptics: true,
                save_to_photo_library: true,
                immersive_tabbar_inset: 64.0,
            }),
            // No cross-vendor launcher badge: launchers count notifications.
            badge: BadgeCapabilities::default(),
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
            pseudo_console: false,
        }
    }
}

use crate::traits::permissions::{PermissionKind, PermissionState, Permissions};

impl Permissions for Platform {
    async fn notification_permission(&self) -> Result<PermissionState, Error> {
        let word = crate::rt::blocking(move || notification_word_call(false)).await?;
        PermissionState::from_native(&word)
    }

    async fn request_notification_permission(&self) -> Result<PermissionState, Error> {
        let word = crate::rt::blocking(move || notification_word_call(true)).await?;
        PermissionState::from_native(&word)
    }

    async fn permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || device_permission_word_call(kind.as_str(), false)).await?;
        PermissionState::from_native(&word)
    }

    async fn request_permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || device_permission_word_call(kind.as_str(), true)).await?;
        PermissionState::from_native(&word)
    }
}
