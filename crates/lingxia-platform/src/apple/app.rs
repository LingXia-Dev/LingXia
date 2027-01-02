use super::ffi;
use crate::AssetFileEntry;
use crate::traits::app_runtime::NativeHost;
use crate::traits::app_runtime::ShowLxApp;
use crate::traits::share::{Share, ShareOutcome, ShareRequest};
use lingxia_error::Error;
#[cfg(target_os = "macos")]
use std::fs;
#[cfg(target_os = "macos")]
use std::fs::OpenOptions;
use std::io::{Cursor, Read};
#[cfg(target_os = "macos")]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::process::Stdio;
#[cfg(target_os = "macos")]
use std::thread;
#[cfg(target_os = "macos")]
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::{SystemTime, UNIX_EPOCH};

/// Platform implementation for Apple platforms (iOS/macOS)
#[derive(Clone)]
pub struct Platform {
    pub data_dir: String,
    pub cache_dir: String,
    /// Preferred languages, `,`-joined, most preferred first.
    pub languages: String,
}

fn apple_store_receipt_present() -> bool {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2_foundation::{NSBundle, NSString};
    let bundle = NSBundle::mainBundle();
    let path: Option<Retained<NSString>> = unsafe { msg_send![&bundle, bundlePath] };
    let Some(path) = path else {
        return false;
    };
    let root = PathBuf::from(path.to_string());
    root.join("_MASReceipt").join("receipt").is_file()
        || root
            .join("Contents")
            .join("_MASReceipt")
            .join("receipt")
            .is_file()
}

impl crate::traits::update::StoreUpdate for Platform {
    async fn open_store_listing(
        &self,
        update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<(), Error> {
        if open_apple_store_listing(&update.to_native_json()) {
            Ok(())
        } else {
            Err(Error::internal("the store listing did not open"))
        }
    }

    async fn present_store_prompt(
        &self,
        update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<crate::traits::update::StorePrompt, Error> {
        let info_json = update.to_native_json();
        // Only arm the click handler when a prompt is actually on screen;
        // a stale slot would hijack a later direct-install restart click.
        set_pending_store_update(Some(&info_json));
        if ffi::notify_app_update_ready(&info_json) {
            Ok(crate::traits::update::StorePrompt::Shown)
        } else {
            set_pending_store_update(None);
            Err(Error::internal("the store update prompt was not shown"))
        }
    }
}

impl crate::traits::update::NativeUpdate for Platform {
    fn self_update_supported(&self) -> bool {
        // macOS can swap its own bundle when the channel is direct; iOS must
        // update through the App Store.
        cfg!(target_os = "macos")
    }

    fn installed_from_store(&self) -> bool {
        apple_store_receipt_present()
    }
}

impl Platform {
    /// Create a new Platform instance
    pub fn new(data_dir: String, cache_dir: String, languages: String) -> Result<Self, Error> {
        super::device::prewarm_platform_market_name();
        Ok(Platform {
            data_dir,
            cache_dir,
            languages,
        })
    }
}

impl NativeHost for Platform {
    fn app_data_dir(&self) -> PathBuf {
        PathBuf::from(&self.data_dir)
    }

    fn app_cache_dir(&self) -> PathBuf {
        PathBuf::from(&self.cache_dir)
    }

    fn get_app_identifier(&self) -> Result<String, Error> {
        use objc2_foundation::NSBundle;
        let bundle = NSBundle::mainBundle();
        if let Some(identifier) = bundle.bundleIdentifier() {
            Ok(identifier.to_string())
        } else {
            Err(Error::internal(
                "Failed to get bundle identifier".to_string(),
            ))
        }
    }

    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        let data = super::resources::read_asset_data(path);

        if data.is_empty() {
            Err(Error::not_found(path.to_string()))
        } else {
            Ok(Box::new(Cursor::new(data)))
        }
    }

    fn asset_file(&self, path: &str) -> Option<PathBuf> {
        super::resources::asset_file(path)
    }

    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        let entries = self.collect_files_recursively(asset_dir);
        Box::new(entries.into_iter())
    }

    fn get_system_locale(&self) -> &str {
        crate::traits::app_runtime::first_language(&self.languages)
    }

    fn preferred_languages(&self) -> Vec<String> {
        crate::traits::app_runtime::split_languages(&self.languages)
    }

    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error> {
        let mode_payload = if request.open_mode == crate::traits::app_runtime::LxAppOpenMode::Sheet
        {
            request.sheet.unwrap_or_default().to_wire_json()
        } else {
            request.panel_id.clone()
        };
        if ffi::open_lxapp(
            &request.appid,
            &request.webtag,
            request.session_id,
            request.open_mode as i32,
            &mode_payload,
        ) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to show lxapp: {request:?}"
            )))
        }
    }

    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error> {
        if ffi::close_lxapp(&appid, session_id) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to hide lxapp: appid={}, session_id={}",
                appid, session_id
            )))
        }
    }

    fn exit(&self) -> Result<(), Error> {
        if ffi::exit_app() {
            Ok(())
        } else {
            Err(Error::internal("Failed to exit app".to_string()))
        }
    }

    fn request_lxapp_main_activation(&self, appid: &str, newly_shown: bool) {
        ffi::request_lxapp_main_activation(appid, newly_shown);
    }

    #[cfg(target_os = "macos")]
    fn lxapp_region_moves(&self) -> crate::traits::app_runtime::LxAppRegionMoves {
        crate::traits::app_runtime::LxAppRegionMoves::FromPlan
    }

    // iOS presents an lxapp in one region; there is no side panel to move to.
    #[cfg(target_os = "ios")]
    fn lxapp_region_moves(&self) -> crate::traits::app_runtime::LxAppRegionMoves {
        crate::traits::app_runtime::LxAppRegionMoves::Unsupported
    }

    // Not called: region moves here are `FromPlan` or `Unsupported`, never `Shell`.
    fn move_app_region(
        &self,
        _appid: &str,
        _to: crate::traits::app_runtime::Region,
    ) -> Result<(), Error> {
        Err(Error::not_supported(
            "moving an lxapp between regions in the shell".to_string(),
        ))
    }

    fn set_app_badge(&self, text: &str) -> Result<bool, Error> {
        // iOS returns false when the notification system refuses the count.
        let written = ffi::set_app_badge(text);
        #[cfg(target_os = "macos")]
        if written && lingxia_host_config::capability::notifications() {
            // The label reaches LaunchServices either way, but the Dock will
            // not draw one for an app that is registered with Notification
            // Center and not allowed — the same state that hides every other
            // app's count. A host that never declared notifications is not
            // registered, so its badge is unaffected and this check is skipped.
            return Ok(notification_word(ffi::notification_permission())? == "granted");
        }
        Ok(written)
    }

    async fn show_notification(
        &self,
        request: &crate::traits::app_runtime::LocalNotificationShow,
    ) -> Result<crate::traits::app_runtime::LocalNotificationStatus, Error> {
        let request = request.clone();
        crate::rt::blocking(move || {
            let status = notification_word(ffi::notification_show(
                &request.id,
                &request.title,
                &request.body,
                &request.activation_token,
                request.deliver_at_ms.map(|ms| ms as i64).unwrap_or(-1),
                request.silent,
                request.post_when_frontmost,
            ))?;
            crate::traits::app_runtime::LocalNotificationStatus::from_native(&status)
                .ok_or_else(|| Error::internal(format!("unexpected show status: {status}")))
        })
        .await
    }

    async fn cancel_notification(&self, id: &str) -> Result<(), Error> {
        let id = id.to_string();
        crate::rt::blocking(move || {
            if ffi::notification_cancel(&id) {
                Ok(())
            } else {
                Err(Error::internal(ffi::notification_last_error()))
            }
        })
        .await
    }

    async fn cancel_all_notifications(&self) -> Result<(), Error> {
        crate::rt::blocking(move || {
            if ffi::notification_cancel_all() {
                Ok(())
            } else {
                Err(Error::internal(ffi::notification_last_error()))
            }
        })
        .await
    }

    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: crate::traits::app_runtime::AnimationType,
    ) -> Result<(), Error> {
        if ffi::navigate(&appid, &webtag, animation_type as i32) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to navigate: appid={}, webtag={}, animation_type={:?}",
                appid, webtag, animation_type
            )))
        }
    }
}

#[cfg(target_os = "macos")]
impl crate::traits::host::Host for Platform {
    type Desktop = Platform;
    type Handheld = crate::traits::host::Absent;
    type Installer = Platform;

    fn desktop(&self) -> Option<&Self::Desktop> {
        Some(self)
    }

    fn handheld(&self) -> Option<&Self::Handheld> {
        None
    }

    fn installer(&self) -> Option<&Self::Installer> {
        crate::traits::update::NativeUpdate::self_update_supported(self).then_some(self)
    }
}

#[cfg(target_os = "ios")]
impl crate::traits::host::Host for Platform {
    type Desktop = crate::traits::host::Absent;
    type Handheld = Platform;
    type Installer = crate::traits::host::Absent;

    fn desktop(&self) -> Option<&Self::Desktop> {
        None
    }

    fn handheld(&self) -> Option<&Self::Handheld> {
        Some(self)
    }

    fn installer(&self) -> Option<&Self::Installer> {
        None
    }
}

impl crate::traits::links::Links for Platform {
    async fn open_url(
        &self,
        req: crate::traits::links::OpenUrlRequest,
    ) -> Result<crate::traits::links::Opened, Error> {
        use crate::traits::links::{OpenUrlTarget, Opened};
        if req.target == OpenUrlTarget::External {
            #[cfg(feature = "dev")]
            if let Some(result) = crate::system_answer::try_open_external(&req) {
                return result.map(|()| Opened::External);
            }
            crate::rt::native_call(|callback_id| {
                if ffi::open_external(
                    &req.owner_appid,
                    req.owner_session_id,
                    &req.url,
                    callback_id,
                ) {
                    Ok(())
                } else {
                    Err(Error::internal("Failed to hand the URL to the system"))
                }
            })
            .await?;
            return Ok(Opened::External);
        }
        if ffi::open_url(
            &req.owner_appid,
            req.owner_session_id,
            &req.url,
            req.target as i32,
        ) {
            let tab_id = ffi::take_opened_url_tab_id();
            Ok(Opened::InApp {
                tab: (!tab_id.is_empty()).then_some(tab_id),
            })
        } else {
            Err(Error::internal(format!(
                "Failed to open URL: owner_appid={}, owner_session_id={}, url={}, target={:?}",
                req.owner_appid, req.owner_session_id, req.url, req.target
            )))
        }
    }

    async fn close_tab(&self, tab_id: &str) -> Result<(), Error> {
        if ffi::close_browser_tab(tab_id) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to close browser tab: {tab_id}"
            )))
        }
    }

    async fn activate_tab(&self, tab_id: &str) -> Result<(), Error> {
        if ffi::activate_browser_tab(tab_id) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "Failed to activate browser tab: {tab_id}"
            )))
        }
    }
}

impl Share for Platform {
    async fn share(&self, request: ShareRequest) -> Result<ShareOutcome, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_share(&request) {
            return result;
        }
        let files_json = serde_json::to_string(&request.files)
            .map_err(|e| Error::internal(format!("Failed to encode share files: {}", e)))?;

        let data = crate::rt::native_call(|callback_id| {
            if ffi::share(
                request.title.as_deref().unwrap_or_default(),
                request.text.as_deref().unwrap_or_default(),
                request.url.as_deref().unwrap_or_default(),
                &files_json,
                callback_id,
            ) {
                Ok(())
            } else {
                Err(Error::internal("Failed to present share sheet".to_string()))
            }
        })
        .await?;

        ShareOutcome::from_native(&data)
            .map_err(|e| Error::internal(format!("share returned invalid payload: {}", e)))
    }
}

impl Platform {
    /// Recursively collect all files from a directory
    fn collect_files_recursively<'a>(
        &'a self,
        dir_path: &str,
    ) -> Vec<Result<AssetFileEntry<'a>, Error>> {
        let mut all_files = Vec::new();
        let mut dirs_to_process = vec![dir_path.to_string()];

        while let Some(current_dir) = dirs_to_process.pop() {
            let contents = super::resources::list_asset_directory(&current_dir);

            for name in contents {
                let full_path = if current_dir.is_empty() || current_dir == "/" {
                    name.clone()
                } else {
                    format!("{}/{}", current_dir.trim_end_matches('/'), name)
                };

                // Try to read as file first
                let data = super::resources::read_asset_data(&full_path);

                if !data.is_empty() {
                    // It's a file, add it to results
                    let reader: Box<dyn Read + 'a> = Box::new(Cursor::new(data));
                    all_files.push(Ok(AssetFileEntry {
                        path: full_path,
                        reader,
                    }));
                } else {
                    // It might be a directory, try to list it
                    let sub_contents = super::resources::list_asset_directory(&full_path);
                    if !sub_contents.is_empty() {
                        // It's a directory with contents, add it to processing queue
                        dirs_to_process.push(full_path);
                    }
                }
            }
        }

        all_files
    }
}

#[cfg(target_os = "macos")]
fn install_update_on_macos(
    platform: &Platform,
    package_path: &Path,
    info_json: &str,
) -> Result<(), Error> {
    if !package_path.exists() {
        return Err(Error::invalid_arg(format!(
            "Update package does not exist: {}",
            package_path.display()
        )));
    }

    // Clear staged bundles / helper scripts left by earlier updates the user
    // never applied, so they don't accumulate. The new ones are created below
    // with fresh names; any previously-staged update is being superseded.
    prune_old_macos_update_artifacts(platform);

    let current_app = current_macos_app_bundle_path()?;
    let prepared = prepare_macos_update_source(platform, package_path, &current_app)?;
    if let Err(error) = ensure_update_runs_on_this_mac(&prepared.source_app) {
        if let Some(path) = &prepared.cleanup_path {
            let _ = fs::remove_dir_all(path);
        }
        return Err(error);
    }
    let helper = write_macos_update_helper(platform, &current_app, &prepared)?;
    let staged = StagedMacosUpdate {
        helper,
        pid: std::process::id(),
        bundle_id: platform.get_app_identifier().ok(),
    };

    // The download already finished silently. Ask the shell to surface the
    // post-download prompt and wait for the user to click before swapping the
    // bundle. `info_json` carries version + notes; store vs force is in that
    // JSON. If there is no shell (headless run), restart immediately.
    if let Ok(mut slot) = pending_store_update_slot().lock() {
        *slot = None;
    }
    let has_ui = ffi::notify_app_update_ready(info_json);
    if has_ui {
        if let Ok(mut slot) = staged_macos_update_slot().lock() {
            *slot = Some(staged);
        }
    } else {
        spawn_and_exit_macos_update(staged)?;
    }
    Ok(())
}

/// A prepared host-app update awaiting the user's confirmation click. Held in
/// `STAGED_MACOS_UPDATE` between `install_update` (which stages it and shows
/// the sidebar callout) and `apply_staged_macos_update` (the click handler).
/// Remove leftover `staged/` bundles and `helper/` scripts from earlier update
/// attempts the user never applied, so they don't accumulate in the cache.
#[cfg(target_os = "macos")]
fn prune_old_macos_update_artifacts(platform: &Platform) {
    let base = platform.app_cache_dir().join("LingXia").join("app_updates");
    for sub in ["staged", "helper"] {
        let Ok(entries) = fs::read_dir(base.join(sub)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

#[cfg(target_os = "macos")]
struct StagedMacosUpdate {
    helper: MacosUpdateHelper,
    pid: u32,
    bundle_id: Option<String>,
}

#[cfg(target_os = "macos")]
fn staged_macos_update_slot() -> &'static std::sync::Mutex<Option<StagedMacosUpdate>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<StagedMacosUpdate>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

#[cfg(target_os = "macos")]
fn spawn_and_exit_macos_update(staged: StagedMacosUpdate) -> Result<(), Error> {
    spawn_macos_update_helper(&staged.helper)?;
    request_current_process_exit(staged.pid, staged.bundle_id);
    Ok(())
}

fn pending_store_update_slot() -> &'static std::sync::Mutex<Option<String>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

fn set_pending_store_update(info_json: Option<&str>) {
    if let Ok(mut slot) = pending_store_update_slot().lock() {
        *slot = info_json.map(str::to_string);
    }
}

fn peek_pending_store_update() -> Option<String> {
    pending_store_update_slot()
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
}

fn open_apple_store_listing(info_json: &str) -> bool {
    let Some(url) = crate::traits::update::store_url_in_update_info(info_json) else {
        log::warn!("[lingxia] store update has no listing URL");
        return false;
    };
    if open_external_url(&url) {
        return true;
    }
    // itms-apps:// can fail when the App Store isn't registered; the
    // HTTPS listing is Apple's Universal Link into the same page.
    if let Some(https) = url.strip_prefix("itms-apps://") {
        return open_external_url(&format!("https://{https}"));
    }
    false
}

fn open_external_url(url: &str) -> bool {
    ffi::open_url(
        "",
        0,
        url,
        crate::traits::app_runtime::OpenUrlTarget::External as i32,
    )
}

/// Apply the update staged by `install_update_on_macos`: launch the swap
/// helper and quit so it can replace the running bundle. Returns `false`
/// when nothing is staged (e.g. the click arrived twice). Invoked from the
/// sidebar "click to restart" callout via the `UpdateRestartClick` app event.
/// A store-channel prompt reuses this click to open the App Store instead.
pub fn apply_staged_macos_update() -> bool {
    if let Some(info) = peek_pending_store_update() {
        return open_apple_store_listing(&info);
    }
    #[cfg(target_os = "macos")]
    {
        let staged = staged_macos_update_slot()
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        match staged {
            Some(staged) => {
                if let Err(error) = spawn_and_exit_macos_update(staged) {
                    log::warn!("Failed to apply staged macOS update: {error}");
                    false
                } else {
                    true
                }
            }
            None => false,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
struct PreparedMacosUpdate {
    source_app: PathBuf,
    cleanup_path: Option<PathBuf>,
}

#[cfg(target_os = "macos")]
struct MacosUpdateHelper {
    script_path: PathBuf,
    log_path: PathBuf,
}

#[cfg(target_os = "macos")]
fn current_macos_app_bundle_path() -> Result<PathBuf, Error> {
    let current_exe = std::env::current_exe().map_err(|e| {
        Error::internal(format!("Failed to resolve current executable path: {}", e))
    })?;

    for ancestor in current_exe.ancestors() {
        if is_app_bundle(ancestor) {
            return fs::canonicalize(ancestor).map_err(|e| {
                Error::internal(format!(
                    "Failed to resolve current app bundle path {}: {}",
                    ancestor.display(),
                    e
                ))
            });
        }
    }

    Err(Error::not_supported(format!(
        "Current process is not running from a macOS app bundle: {}",
        current_exe.display()
    )))
}

#[cfg(target_os = "macos")]
const CPU_TYPE_X86_64: u32 = 0x0100_0007;
#[cfg(target_os = "macos")]
const CPU_TYPE_ARM64: u32 = 0x0100_000c;

/// Refuse an update whose executable this Mac cannot run. The swap deletes
/// the old bundle, so installing it would leave an app that neither launches
/// nor updates again; staying on the current version is recoverable.
#[cfg(target_os = "macos")]
fn ensure_update_runs_on_this_mac(source_app: &Path) -> Result<(), Error> {
    let executable = bundle_executable_path(source_app).ok_or_else(|| {
        Error::invalid_arg(format!(
            "Update bundle has no executable: {}",
            source_app.display()
        ))
    })?;
    let mut header = Vec::new();
    fs::File::open(&executable)
        .and_then(|file| file.take(4096).read_to_end(&mut header))
        .map_err(|e| {
            Error::internal(format!(
                "Failed to read update executable {}: {}",
                executable.display(),
                e
            ))
        })?;
    let slices = macho_cpu_types(&header).ok_or_else(|| {
        Error::invalid_arg(format!(
            "Update executable is not Mach-O: {}",
            executable.display()
        ))
    })?;
    if mac_can_run(&slices, mac_has_apple_silicon()) {
        return Ok(());
    }
    Err(Error::not_supported(format!(
        "Update {} has no slice this Mac can run; keeping the installed version",
        source_app.display()
    )))
}

/// Apple silicon runs arm64 natively and x86_64 under Rosetta; Intel runs
/// only x86_64.
#[cfg(target_os = "macos")]
fn mac_can_run(slices: &[u32], apple_silicon: bool) -> bool {
    slices.contains(&CPU_TYPE_X86_64) || (apple_silicon && slices.contains(&CPU_TYPE_ARM64))
}

/// The hardware, not this process: an x86_64 build under Rosetta still sees
/// `hw.optional.arm64 = 1`.
#[cfg(target_os = "macos")]
fn mac_has_apple_silicon() -> bool {
    unsafe extern "C" {
        fn sysctlbyname(
            name: *const std::ffi::c_char,
            oldp: *mut std::ffi::c_void,
            oldlenp: *mut usize,
            newp: *mut std::ffi::c_void,
            newlen: usize,
        ) -> i32;
    }
    let mut value: i32 = 0;
    let mut size = std::mem::size_of::<i32>();
    let rc = unsafe {
        sysctlbyname(
            c"hw.optional.arm64".as_ptr(),
            (&mut value as *mut i32).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    rc == 0 && value == 1
}

#[cfg(target_os = "macos")]
fn bundle_executable_path(bundle_path: &Path) -> Option<PathBuf> {
    use objc2::rc::Retained;
    use objc2::{ClassType, msg_send};
    use objc2_foundation::{NSBundle, NSString};

    let path = NSString::from_str(bundle_path.to_str()?);
    let bundle: Option<Retained<NSBundle>> =
        unsafe { msg_send![NSBundle::class(), bundleWithPath: &*path] };
    let executable: Option<Retained<NSString>> = unsafe { msg_send![&*bundle?, executablePath] };
    Some(PathBuf::from(executable?.to_string()))
}

/// CPU types of a thin or fat Mach-O header; `None` if not Mach-O.
#[cfg(target_os = "macos")]
fn macho_cpu_types(header: &[u8]) -> Option<Vec<u32>> {
    let be = |at: usize| Some(u32::from_be_bytes(header.get(at..at + 4)?.try_into().ok()?));
    let le = |at: usize| Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?));
    match be(0)? {
        magic @ (0xcafe_babe | 0xcafe_babf) => {
            let stride = if magic == 0xcafe_babf { 32 } else { 20 };
            let count = be(4)? as usize;
            (0..count).map(|i| be(8 + i * stride)).collect()
        }
        0xcffa_edfe | 0xcefa_edfe => Some(vec![le(4)?]),
        _ => None,
    }
}

/// Returns true if the file begins with the ZIP local-file-header magic
/// (`PK\x03\x04`). Used to recognize a downloaded update package that was
/// saved without a `.zip` extension.
#[cfg(target_os = "macos")]
fn file_has_zip_magic(path: &Path) -> bool {
    use std::io::Read as _;
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    matches!(file.read_exact(&mut magic), Ok(())) && magic == [0x50, 0x4B, 0x03, 0x04]
}

#[cfg(target_os = "macos")]
fn prepare_macos_update_source(
    platform: &Platform,
    package_path: &Path,
    current_app: &Path,
) -> Result<PreparedMacosUpdate, Error> {
    if is_app_bundle(package_path) {
        return Ok(PreparedMacosUpdate {
            source_app: fs::canonicalize(package_path).map_err(|e| {
                Error::internal(format!(
                    "Failed to resolve update app bundle {}: {}",
                    package_path.display(),
                    e
                ))
            })?,
            cleanup_path: None,
        });
    }

    // Accept the package as a zip by extension OR by content. The downloader
    // saves the verified package without an extension (e.g. `app_0.2.7_0.2.7`),
    // so sniff the zip magic (`PK\x03\x04`) rather than relying on the name.
    let ext = package_path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    let is_zip = matches!(ext.as_deref(), Some("zip")) || file_has_zip_magic(package_path);
    if !is_zip {
        return Err(Error::invalid_arg(format!(
            "Unsupported macOS update package {}. Expected a signed .zip or a staged .app bundle.",
            package_path.display()
        )));
    }

    let stamp = unique_update_stamp();
    let staging_root = platform
        .app_cache_dir()
        .join("LingXia")
        .join("app_updates")
        .join("staged")
        .join(stamp);
    let extract_root = staging_root.join("expanded");
    fs::create_dir_all(&extract_root).map_err(|e| {
        Error::internal(format!(
            "Failed to create update staging directory {}: {}",
            extract_root.display(),
            e
        ))
    })?;

    let status = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(package_path)
        .arg(&extract_root)
        .status()
        .map_err(|e| {
            Error::internal(format!(
                "Failed to extract update archive {}: {}",
                package_path.display(),
                e
            ))
        })?;
    if !status.success() {
        return Err(Error::internal(format!(
            "Failed to extract update archive {}: {}",
            package_path.display(),
            status
        )));
    }

    Ok(PreparedMacosUpdate {
        source_app: find_single_app_bundle(&extract_root, current_app.file_name())?,
        cleanup_path: Some(staging_root),
    })
}

#[cfg(target_os = "macos")]
fn find_single_app_bundle(
    root: &Path,
    preferred_bundle_name: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, Error> {
    let mut candidates = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| {
            Error::internal(format!(
                "Failed to inspect extracted update bundle {}: {}",
                dir.display(),
                e
            ))
        })?;

        for entry in entries {
            let path = entry
                .map_err(|e| {
                    Error::internal(format!(
                        "Failed to inspect extracted update entry in {}: {}",
                        dir.display(),
                        e
                    ))
                })?
                .path();

            if is_app_bundle(&path) {
                candidates.push(path);
                continue;
            }

            if path.is_dir() {
                stack.push(path);
            }
        }
    }

    if candidates.is_empty() {
        return Err(Error::invalid_arg(format!(
            "Update archive does not contain a .app bundle: {}",
            root.display()
        )));
    }

    let selected = if candidates.len() == 1 {
        candidates.remove(0)
    } else if let Some(bundle_name) = preferred_bundle_name {
        let mut matching = candidates
            .into_iter()
            .filter(|path| path.file_name() == Some(bundle_name))
            .collect::<Vec<_>>();
        match matching.len() {
            1 => matching.remove(0),
            0 => {
                return Err(Error::invalid_arg(format!(
                    "Update archive contains multiple .app bundles and none matches current app '{}': {}",
                    bundle_name.to_string_lossy(),
                    root.display()
                )));
            }
            _ => {
                return Err(Error::invalid_arg(format!(
                    "Update archive contains multiple .app bundles matching current app '{}': {}",
                    bundle_name.to_string_lossy(),
                    root.display()
                )));
            }
        }
    } else {
        return Err(Error::invalid_arg(format!(
            "Update archive contains multiple .app bundles: {}",
            root.display()
        )));
    };

    fs::canonicalize(&selected).map_err(|e| {
        Error::internal(format!(
            "Failed to resolve extracted app bundle {}: {}",
            selected.display(),
            e
        ))
    })
}

#[cfg(target_os = "macos")]
fn write_macos_update_helper(
    platform: &Platform,
    current_app: &Path,
    prepared: &PreparedMacosUpdate,
) -> Result<MacosUpdateHelper, Error> {
    let helper_dir = platform
        .app_cache_dir()
        .join("LingXia")
        .join("app_updates")
        .join("helper");
    fs::create_dir_all(&helper_dir).map_err(|e| {
        Error::internal(format!(
            "Failed to create update helper directory {}: {}",
            helper_dir.display(),
            e
        ))
    })?;

    let stamp = unique_update_stamp();
    let script_path = helper_dir.join(format!("apply-macos-update-{stamp}.sh"));
    let log_path = helper_dir.join(format!("apply-macos-update-{stamp}.log"));
    let backup_path = current_app.with_file_name(format!(
        "{}.lingxia-updating-{}",
        current_app
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("app"),
        stamp
    ));
    let privileged_apply_command = format!(
        "/bin/sh {} --apply >> {} 2>&1",
        shell_quote(&script_path),
        shell_quote(&log_path)
    );
    let privileged_apply_osascript = shell_quote_str(&format!(
        "do shell script {} with administrator privileges",
        apple_script_quote_str(&privileged_apply_command)
    ));

    let script = format!(
        r#"#!/bin/sh
set -eu

PID={pid}
TARGET_APP={target_app}
SOURCE_APP={source_app}
BACKUP_APP={backup_app}
CLEANUP_PATH={cleanup_path}
HELPER_PATH={helper_path}
MODE="${{1:-}}"

wait_for_target_exit() {{
  attempt=0
  while kill -0 "$PID" 2>/dev/null; do
    attempt=$((attempt + 1))
    if [ "$attempt" -eq 120 ]; then
      kill -TERM "$PID" 2>/dev/null || true
    fi
    if [ "$attempt" -eq 160 ]; then
      kill -KILL "$PID" 2>/dev/null || true
    fi
    sleep 0.5
  done
}}

apply_update() {{
  if [ -e "$BACKUP_APP" ]; then
    rm -rf "$BACKUP_APP"
  fi

  if [ -d "$TARGET_APP" ]; then
    mv "$TARGET_APP" "$BACKUP_APP"
  fi

  if ! /usr/bin/ditto "$SOURCE_APP" "$TARGET_APP"; then
    rm -rf "$TARGET_APP"
    if [ -d "$BACKUP_APP" ]; then
      mv "$BACKUP_APP" "$TARGET_APP"
    fi
    return 1
  fi

  if [ -d "$BACKUP_APP" ]; then
    rm -rf "$BACKUP_APP"
  fi
}}

cleanup_update_artifacts() {{
  if [ -n "$CLEANUP_PATH" ] && [ -e "$CLEANUP_PATH" ]; then
    rm -rf "$CLEANUP_PATH"
  fi
}}

finish_success() {{
  /usr/bin/open "$TARGET_APP"
  cleanup_update_artifacts
  rm -f "$HELPER_PATH"
}}

can_replace_directly() {{
  [ -w "$(dirname "$TARGET_APP")" ]
}}

if [ "$MODE" = "--apply" ]; then
  apply_update
  finish_success
  exit 0
fi

wait_for_target_exit

if can_replace_directly; then
  apply_update
  finish_success
  exit 0
fi

if ! /usr/bin/osascript -e {privileged_apply_osascript}; then
  exit 1
fi

"#,
        pid = std::process::id(),
        target_app = shell_quote(current_app),
        source_app = shell_quote(&prepared.source_app),
        backup_app = shell_quote(&backup_path),
        cleanup_path = shell_quote_optional(prepared.cleanup_path.as_deref()),
        helper_path = shell_quote(&script_path),
        privileged_apply_osascript = privileged_apply_osascript,
    );

    fs::write(&script_path, script).map_err(|e| {
        Error::internal(format!(
            "Failed to write update helper script {}: {}",
            script_path.display(),
            e
        ))
    })?;

    let mut perms = fs::metadata(&script_path)
        .map_err(|e| {
            Error::internal(format!(
                "Failed to inspect update helper script {}: {}",
                script_path.display(),
                e
            ))
        })?
        .permissions();
    perms.set_mode(0o700);
    fs::set_permissions(&script_path, perms).map_err(|e| {
        Error::internal(format!(
            "Failed to mark update helper script executable {}: {}",
            script_path.display(),
            e
        ))
    })?;

    Ok(MacosUpdateHelper {
        script_path,
        log_path,
    })
}

#[cfg(target_os = "macos")]
fn spawn_macos_update_helper(helper: &MacosUpdateHelper) -> Result<(), Error> {
    let stdout = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&helper.log_path)
        .map_err(|e| {
            Error::internal(format!(
                "Failed to create update helper log {}: {}",
                helper.log_path.display(),
                e
            ))
        })?;
    let stderr = stdout.try_clone().map_err(|e| {
        Error::internal(format!(
            "Failed to duplicate update helper log handle {}: {}",
            helper.log_path.display(),
            e
        ))
    })?;

    Command::new("nohup")
        .arg("/bin/sh")
        .arg(&helper.script_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|e| {
            Error::internal(format!(
                "Failed to launch update helper {}: {}",
                helper.script_path.display(),
                e
            ))
        })?;

    Ok(())
}

#[cfg(target_os = "macos")]
fn request_current_process_exit(pid: u32, bundle_id: Option<String>) {
    let _ = thread::Builder::new()
        .name("lingxia-macos-update-exit".to_string())
        .spawn(move || {
            if let Some(bundle_id) = bundle_id {
                let script = format!(
                    "tell application id \"{}\" to quit",
                    bundle_id.replace('\\', "\\\\").replace('"', "\\\"")
                );
                let _ = Command::new("/usr/bin/osascript")
                    .arg("-e")
                    .arg(script)
                    .status();
            }

            thread::sleep(Duration::from_millis(800));
            let _ = Command::new("/bin/kill")
                .arg("-TERM")
                .arg(pid.to_string())
                .status();
        });
}

#[cfg(target_os = "macos")]
fn unique_update_stamp() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    format!("{}-{}", millis, std::process::id())
}

#[cfg(target_os = "macos")]
fn is_app_bundle(path: &Path) -> bool {
    path.is_dir()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
}

#[cfg(target_os = "macos")]
fn shell_quote(path: &Path) -> String {
    shell_quote_str(&path.to_string_lossy())
}

#[cfg(target_os = "macos")]
fn shell_quote_optional(path: Option<&Path>) -> String {
    path.map(shell_quote).unwrap_or_else(|| "''".to_string())
}

#[cfg(target_os = "macos")]
fn shell_quote_str(value: &str) -> String {
    format!("'{}'", value.replace('\'', r#"'\''"#))
}

#[cfg(target_os = "macos")]
fn apple_script_quote_str(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The Swift side answers with a word, or empty after recording why it failed.
fn notification_word(word: String) -> Result<String, Error> {
    if !word.is_empty() {
        return Ok(word);
    }
    let detail = ffi::notification_last_error();
    Err(Error::internal(if detail.is_empty() {
        "notification request failed".into()
    } else {
        detail
    }))
}

fn device_permission_word(name: &str, raw: String) -> Result<String, Error> {
    if raw == "timeout" {
        return Err(Error::internal(format!(
            "{name} permission request timed out"
        )));
    }
    if let Some(detail) = raw.strip_prefix("error:") {
        return Err(Error::internal(detail.to_string()));
    }
    if raw.is_empty() {
        return Err(Error::internal(format!("{name} permission request failed")));
    }
    Ok(raw)
}

#[cfg(all(test, target_os = "macos"))]
mod update_arch_tests {
    use super::{CPU_TYPE_ARM64, CPU_TYPE_X86_64, mac_can_run, macho_cpu_types};

    #[test]
    fn intel_macs_refuse_arm64_only_updates() {
        assert!(mac_can_run(&[CPU_TYPE_ARM64], true));
        assert!(mac_can_run(&[CPU_TYPE_X86_64], true));
        assert!(mac_can_run(&[CPU_TYPE_X86_64, CPU_TYPE_ARM64], false));
        assert!(!mac_can_run(&[CPU_TYPE_ARM64], false));
    }

    #[test]
    fn reads_thin_and_fat_headers() {
        let mut thin = 0xfeed_facf_u32.to_le_bytes().to_vec();
        thin.extend(CPU_TYPE_ARM64.to_le_bytes());
        assert_eq!(macho_cpu_types(&thin), Some(vec![CPU_TYPE_ARM64]));

        let mut fat = 0xcafe_babe_u32.to_be_bytes().to_vec();
        fat.extend(2u32.to_be_bytes());
        for cpu in [CPU_TYPE_X86_64, CPU_TYPE_ARM64] {
            fat.extend(cpu.to_be_bytes());
            fat.extend([0; 16]);
        }
        assert_eq!(
            macho_cpu_types(&fat),
            Some(vec![CPU_TYPE_X86_64, CPU_TYPE_ARM64])
        );
        assert_eq!(macho_cpu_types(b"#!/bin/sh"), None);
    }
}

#[cfg(target_os = "macos")]
use crate::traits::capabilities::DesktopCapabilities;
#[cfg(target_os = "ios")]
use crate::traits::capabilities::HandheldCapabilities;
use crate::traits::capabilities::{
    BadgeCapabilities, Capabilities, HostCapabilities, Os, PermissionKinds, PickerCapabilities,
};

impl HostCapabilities for Platform {
    #[cfg(target_os = "macos")]
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: Os::Macos,
            desktop: Some(DesktopCapabilities {
                tray: true,
                banner: true,
                // `SMAppService` needs macOS 13.
                autostart: super::autostart_probe_supported(),
                windows: true,
                full_chrome: true,
            }),
            handheld: None,
            badge: BadgeCapabilities {
                app_icon: true,
                app_icon_text: true,
                tray: true,
            },
            permissions: PermissionKinds {
                location: true,
                camera: true,
                photos: true,
                microphone: true,
            },
            pickers: PickerCapabilities {
                directory: true,
                camera: true,
            },
            tabs: crate::traits::capabilities::TabControl::Named,
            presentation: crate::traits::capabilities::PresentationContract {
                runtime_creates_first_page: false,
                runtime_activates_main:
                    crate::traits::capabilities::MainActivation::WhenAlreadyListed,
                runtime_reports_page_visible: false,
                host_drives_switcher: true,
            },
            pseudo_console: false,
        }
    }

    #[cfg(target_os = "ios")]
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: Os::Ios,
            desktop: None,
            handheld: Some(HandheldCapabilities {
                haptics: true,
                save_to_photo_library: true,
                // Includes the common home-indicator safe area.
                immersive_tabbar_inset: 64.0,
            }),
            // The notification system draws the home-screen badge, from a count.
            badge: BadgeCapabilities {
                app_icon: true,
                app_icon_text: false,
                tray: false,
            },
            permissions: PermissionKinds {
                location: true,
                camera: true,
                photos: true,
                microphone: true,
            },
            pickers: PickerCapabilities {
                directory: true,
                camera: true,
            },
            tabs: crate::traits::capabilities::TabControl::Named,
            presentation: crate::traits::capabilities::PresentationContract::default(),
            pseudo_console: false,
        }
    }
}

use crate::traits::permissions::{PermissionKind, PermissionState, Permissions};

impl Permissions for Platform {
    async fn notification_permission(&self) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || notification_word(ffi::notification_permission())).await?;
        PermissionState::from_native(&word)
    }

    async fn request_notification_permission(&self) -> Result<PermissionState, Error> {
        let word =
            crate::rt::blocking(move || notification_word(ffi::notification_request_permission()))
                .await?;
        PermissionState::from_native(&word)
    }

    async fn permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        let word = crate::rt::blocking(move || {
            device_permission_word(kind.as_str(), ffi::device_permission(kind.as_str()))
        })
        .await?;
        PermissionState::from_native(&word)
    }

    async fn request_permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        let word = crate::rt::blocking(move || {
            device_permission_word(kind.as_str(), ffi::device_request_permission(kind.as_str()))
        })
        .await?;
        PermissionState::from_native(&word)
    }

    async fn open_permission_settings(&self, name: &'static str) -> Result<(), Error> {
        if crate::rt::blocking(move || Ok::<_, Error>(ffi::open_permission_settings(name))).await? {
            Ok(())
        } else {
            Err(Error::internal("the system settings did not open"))
        }
    }
}

#[cfg(target_os = "macos")]
impl crate::traits::host::DesktopChrome for Platform {
    fn set_tray(&self, patch: &crate::traits::host::TrayPatch) -> Result<(), Error> {
        if let Some(icon) = &patch.icon {
            self.set_tray_icon(icon)?;
        }
        if let Some(title) = &patch.title {
            self.set_tray_title(title)?;
        }
        if let Some(visible) = patch.visible {
            self.set_tray_visible(visible)?;
        }
        Ok(())
    }

    fn set_tray_badge(&self, text: &str) -> Result<bool, Error> {
        // False is "no visible status item", not a failure: a declared tray
        // stays hidden until `lx.control.tray.update({ visible: true })`.
        Ok(ffi::set_tray_badge(text))
    }

    fn set_shell_sidebar_actions(
        &self,
        items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error> {
        // A shell-less host (runner phone shape) answers false; that is a
        // cosmetic absence, not an error.
        let json =
            serde_json::to_string(items).map_err(|error| Error::internal(error.to_string()))?;
        let _ = ffi::set_sidebar_actions(&json);
        Ok(())
    }

    fn set_shell_pins(&self, items: &[lingxia_shell::ShellPin]) -> Result<(), Error> {
        let json =
            serde_json::to_string(items).map_err(|error| Error::internal(error.to_string()))?;
        let _ = ffi::set_shell_pins(&json);
        Ok(())
    }

    fn set_control_session_indicator(&self, active: bool) -> Result<(), Error> {
        // No shell (headless) is not an error: there is nothing to show it on.
        let _ = ffi::set_control_session_indicator(active);
        Ok(())
    }

    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        match ffi::autostart_is_enabled() {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::not_supported(
                "autostart requires a macOS 13+ app shell".to_string(),
            )),
        }
    }

    async fn show_banner(
        &self,
        request: &crate::traits::app_runtime::DesktopBannerShow,
        source: Option<&crate::traits::app_runtime::DesktopBannerSource>,
    ) -> Result<crate::traits::app_runtime::DesktopBannerPending, Error> {
        let request = request.clone();
        let source = source.cloned();
        crate::rt::blocking(move || crate::desktop::banner::enqueue_show_from(request, source))
            .await
    }

    fn dismiss_banner(&self, id: &str) -> Result<(), Error> {
        crate::desktop::banner::dismiss(id);
        Ok(())
    }

    fn autostart_set_enabled(&self, enabled: bool) -> Result<(), Error> {
        if ffi::autostart_set_enabled(enabled) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to update login item registration".to_string(),
            ))
        }
    }

    fn set_tray_menu(
        &self,
        items: &[crate::traits::app_runtime::TrayMenuItem],
    ) -> Result<(), Error> {
        let items_json = &crate::traits::app_runtime::TrayMenuItem::native_json(items);
        if ffi::set_tray_menu(items_json) {
            Ok(())
        } else {
            Err(Error::internal("Failed to set tray menu".to_string()))
        }
    }

    fn set_tray_click_intercept(&self, intercept: bool) -> Result<(), Error> {
        if ffi::set_tray_click_intercept(intercept) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to set tray click intercept".to_string(),
            ))
        }
    }
}

#[cfg(target_os = "macos")]
impl crate::traits::host::SelfInstall for Platform {
    fn install_update(&self, package_path: &Path, info_json: &str) -> Result<(), Error> {
        #[cfg(target_os = "macos")]
        {
            install_update_on_macos(self, package_path, info_json)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (package_path, info_json);
            Err(Error::not_supported(
                "install_update is only supported on macOS".to_string(),
            ))
        }
    }
}

#[cfg(target_os = "macos")]
impl Platform {
    fn set_tray_icon(&self, icon: &str) -> Result<(), Error> {
        if ffi::set_tray_icon(icon) {
            Ok(())
        } else {
            Err(Error::not_found(format!("tray icon not found: {icon}")))
        }
    }

    fn set_tray_title(&self, text: &str) -> Result<(), Error> {
        if ffi::set_tray_title(text) {
            Ok(())
        } else {
            Err(Error::internal("Failed to set tray title".to_string()))
        }
    }

    fn set_tray_visible(&self, visible: bool) -> Result<(), Error> {
        if ffi::set_tray_visible(visible) {
            Ok(())
        } else {
            Err(Error::internal("Failed to set tray visibility".to_string()))
        }
    }
}
