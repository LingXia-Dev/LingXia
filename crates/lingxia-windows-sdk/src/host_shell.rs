//! The SDK's one `WindowsShell`. It is installed with the components tier; the
//! default host, the shell chrome and the tray turn their parts on as they install.

#[cfg(feature = "runtime")]
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use lingxia_error::Error;
use lingxia_platform::traits::PlatformFuture;
use lingxia_platform::traits::app_runtime::{OpenUrlRequest, Opened};
use lingxia_platform::traits::gesture::PullRefreshIndicator;
use lingxia_platform::windows::{
    PagePull, PageWebViewOutcome, WindowsAutomationProbe, WindowsManagedSurfaces,
    WindowsNativeComponents, WindowsShell, WindowsSwitcher, WindowsTray,
};
use lingxia_surface::LayoutPresentationPlan;
use lingxia_webview::WebTag;

pub(crate) struct SdkShell {
    components: AtomicBool,
    #[cfg(feature = "runtime")]
    default_host: AtomicBool,
    #[cfg(feature = "shell-chrome")]
    shell_chrome: AtomicBool,
    #[cfg(feature = "runtime")]
    tray_assets: OnceLock<PathBuf>,
}

static SHELL: OnceLock<Arc<SdkShell>> = OnceLock::new();

/// The shell, installed with the platform on first use.
fn shell() -> &'static SdkShell {
    let mut fresh = false;
    let shell = SHELL.get_or_init(|| {
        fresh = true;
        Arc::new(SdkShell {
            components: AtomicBool::new(false),
            #[cfg(feature = "runtime")]
            default_host: AtomicBool::new(false),
            #[cfg(feature = "shell-chrome")]
            shell_chrome: AtomicBool::new(false),
            #[cfg(feature = "runtime")]
            tray_assets: OnceLock::new(),
        })
    });
    if fresh && let Err(err) = lingxia_platform::install_windows_shell(shell.clone()) {
        log::error!("the SDK shell could not be installed: {err}");
    }
    shell
}

pub(crate) fn enable_components() {
    shell().components.store(true, Ordering::Release);
}

#[cfg(feature = "runtime")]
pub(crate) fn enable_default_host() {
    shell().default_host.store(true, Ordering::Release);
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn enable_shell_chrome() {
    shell().shell_chrome.store(true, Ordering::Release);
}

/// A declared tray answers before its icon is up: home's Logic starts with the runtime and reads
/// then what this host has.
#[cfg(feature = "runtime")]
pub(crate) fn enable_tray(asset_dir: &Path) {
    if crate::tray_icon::await_install(asset_dir) {
        let _ = shell().tray_assets.set(asset_dir.to_path_buf());
    }
}

impl SdkShell {
    fn components(&self) -> bool {
        self.components.load(Ordering::Acquire)
    }

    #[cfg(feature = "runtime")]
    fn default_host(&self) -> bool {
        self.default_host.load(Ordering::Acquire)
    }

    #[cfg(feature = "shell-chrome")]
    fn chrome(&self) -> bool {
        self.shell_chrome.load(Ordering::Acquire)
    }
}

fn exit_host() {
    #[cfg(feature = "shell-chrome")]
    crate::shell::terminal_panel::save_for_next_start();
    if crate::HOST_MESSAGE_LOOP_THREAD.get().is_some() {
        crate::request_host_message_loop_exit();
    } else {
        std::process::exit(0);
    }
}

impl WindowsShell for SdkShell {
    fn request_chrome_sync(&self, appid: &str) {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            crate::shell::request_related_shell_sync(appid);
        }
        crate::window_host::floor::refresh(Some(appid));
    }

    // Off the caller's thread: an awaited `lx.app.tabBar.update()` completes once applied.
    fn apply_page_chrome(&self, appid: &str, done: Box<dyn FnOnce(bool) + Send>) {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            let appid = appid.to_string();
            std::mem::drop(lingxia::task::spawn(async move {
                crate::shell::sync_related_shell_layouts(&appid);
                done(true);
            }));
            return;
        }
        let _ = appid;
        done(true);
    }

    // A framed simulated phone answers with its floating pill's page-space rect.
    fn capsule_rect(&self, appid: &str) -> Option<String> {
        let _ = appid;
        #[cfg(all(feature = "device-frame", feature = "shell-chrome"))]
        if self.chrome() {
            return crate::device_frame::device_frame_capsule_page_rect();
        }
        None
    }

    fn floating_tab_bar_inset(&self, appid: &str) -> Option<f64> {
        let _ = appid;
        #[cfg(all(feature = "device-frame", feature = "shell-chrome"))]
        if self.chrome() {
            return crate::shell::tab_capsule_cover(appid);
        }
        None
    }

    fn activate_main(&self, appid: &str, newly_shown: bool) {
        #[cfg(feature = "runtime")]
        if crate::tray_icon::restore_popover(appid) {
            return;
        }
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            crate::shell::request_lxapp_main_activation(appid, newly_shown);
            return;
        }
        // Without chrome no layout pass moves the page out of the popover.
        #[cfg(feature = "runtime")]
        if crate::tray_icon::popover_app_id() == Some(appid)
            && !crate::window_host::has_main_on_screen(appid)
            && let Some(page) = lxapp::try_get(appid).and_then(|app| app.current_page().ok())
        {
            if let Err(error) = crate::window_host::present_webview_in_active_group(&page.webtag())
            {
                log::warn!("Failed to present main for {appid}: {error}");
            }
            return;
        }
        let _ = appid;
        crate::window_host::come_forward_for_shown(newly_shown);
    }

    fn main_shown(&self, appid: &str) {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            crate::shell::lxapp_main_shown(appid);
        }
        #[cfg(not(feature = "shell-chrome"))]
        let _ = appid;
    }

    fn aside_shown(&self, newly_shown: bool) {
        crate::window_host::come_forward_for_shown(newly_shown);
    }

    fn present_layout(&self, plan: &LayoutPresentationPlan) {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            crate::shell::apply_windows_layout_plan(plan);
        }
        let _ = plan;
    }

    // In-app targets become browser tabs; anything else goes to the OS.
    fn open_url(&self, request: &OpenUrlRequest) -> Result<Option<Opened>, Error> {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            return crate::shell::handle_open_url_request(request);
        }
        let _ = request;
        Ok(None)
    }

    fn close_tab(&self, tab_id: &str) -> bool {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            return crate::shell::handle_close_browser_tab(tab_id);
        }
        let _ = tab_id;
        false
    }

    fn activate_tab(&self, tab_id: String) -> PlatformFuture {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            return crate::shell::handle_activate_browser_tab(tab_id);
        }
        let _ = tab_id;
        Box::pin(async { Err(Error::not_supported("browser tab".to_string())) })
    }

    fn await_page_webview(&self, webtag: WebTag, done: Box<dyn FnOnce(PageWebViewOutcome) + Send>) {
        #[cfg(feature = "runtime")]
        if self.default_host() {
            lxapp::await_page_webview_then(
                &webtag.extract_appid(),
                webtag.session_id().unwrap_or(0),
                Some(webtag.key()),
                move |outcome| {
                    done(match outcome {
                        lxapp::PageWebViewAwait::Ready(_) => PageWebViewOutcome::Ready,
                        lxapp::PageWebViewAwait::Gone => PageWebViewOutcome::Gone,
                        lxapp::PageWebViewAwait::Failed(reason) => {
                            PageWebViewOutcome::Failed(reason)
                        }
                    })
                },
            );
            return;
        }
        let _ = webtag;
        done(PageWebViewOutcome::Ready);
    }

    fn automation_hold_changed(&self) {
        crate::window_host::automation_hold_changed();
    }

    // Chrome paints from `host_appearance_dark()`; WebViews and the terminal are told here.
    fn color_mode_changed(&self) {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            crate::shell::apply_windows_host_color_mode();
        }
        #[cfg(not(feature = "shell-chrome"))]
        crate::window_host::repaint_all_host_chrome();
    }

    fn host_roles_changed(&self) {
        crate::window_host::repaint_all_host_chrome();
        crate::window_host::floor::refresh(None);
    }

    fn lift_launch_face(&self) {
        #[cfg(feature = "runtime")]
        if self.default_host() {
            crate::window_host::reveal_initial_home_window();
        }
    }

    // The host's message loop quits when it owns one; a bare process just ends.
    fn exit(&self) {
        exit_host();
    }

    #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
    fn request_exit(&self) {
        if !crate::shell::terminal_panel::ask_to_quit(None, exit_host) {
            exit_host();
        }
    }

    fn tray(&self) -> Option<&dyn WindowsTray> {
        #[cfg(feature = "runtime")]
        if self.tray_assets.get().is_some() {
            return Some(self);
        }
        None
    }

    fn switcher(&self) -> Option<&dyn WindowsSwitcher> {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            return Some(self);
        }
        None
    }

    fn managed_surfaces(&self) -> Option<&dyn WindowsManagedSurfaces> {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            return Some(self);
        }
        None
    }

    fn native_components(&self) -> Option<&dyn WindowsNativeComponents> {
        self.components()
            .then_some(self as &dyn WindowsNativeComponents)
    }

    fn automation(&self) -> Option<&dyn WindowsAutomationProbe> {
        #[cfg(feature = "shell-chrome")]
        if self.chrome() {
            return Some(self);
        }
        None
    }
}

#[cfg(feature = "runtime")]
impl WindowsTray for SdkShell {
    fn set_menu(&self, items_json: &str) {
        crate::tray_icon::set_menu(items_json);
    }

    fn apply_change(&self, change: lingxia_platform::WindowsTrayChange) -> Result<bool, Error> {
        let assets = self
            .tray_assets
            .get()
            .ok_or_else(|| Error::not_supported("no Windows tray is installed".to_string()))?;
        crate::tray_icon::apply_change(assets, change)
    }

    fn set_click_intercept(&self, intercept: bool) {
        crate::tray_icon::set_click_intercept(intercept);
    }

    fn present_update_ready(&self) -> bool {
        crate::tray_icon::present_update_ready()
    }
}

#[cfg(feature = "shell-chrome")]
impl WindowsSwitcher for SdkShell {
    fn set_sidebar_actions(&self, items: &[lingxia_shell::ResolvedShellSidebarAction]) -> bool {
        crate::shell::set_runtime_sidebar_actions(items)
    }

    fn set_pins(&self, items: &[lingxia_shell::ShellPin]) -> bool {
        crate::shell::set_runtime_shell_pins(items)
    }

    fn move_region(&self, appid: &str, to_main: bool, edge: &str) -> bool {
        crate::shell::move_lxapp_region_for_api(appid, to_main, edge)
    }

    fn app_hidden(&self, appid: &str) {
        if crate::shell::take_lxapp_main_activation(appid).is_some() {
            log::debug!("dropped lxapp main activation for hidden {appid}");
        }
    }
}

#[cfg(feature = "shell-chrome")]
impl WindowsManagedSurfaces for SdkShell {
    fn set_visible(
        &self,
        surface_id: &str,
        visible: bool,
        role: &str,
        edge: &str,
        done: lingxia_platform::traits::ui::ManagedSurfaceCompletion,
    ) -> bool {
        crate::shell::set_managed_surface_visible_for_api(surface_id, visible, role, edge, done)
    }

    fn close(&self, surface_id: &str, capability: &str, role: &str) -> bool {
        crate::shell::close_managed_surface_for_api(surface_id, capability, role)
    }

    fn open_native(
        &self,
        surface_id: &str,
        capability: &str,
        instance_key: Option<&str>,
        role: &str,
        edge: &str,
        done: lingxia_platform::traits::ui::ManagedSurfaceCompletion,
    ) -> bool {
        crate::shell::open_managed_native_surface_for_api(
            surface_id,
            capability,
            instance_key,
            role,
            edge,
            done,
        )
    }

    fn aside_event(&self, event: lingxia_windows_contract::WindowsAsidePanelEvent) {
        crate::shell::handle_managed_aside_event(event);
    }
}

impl WindowsNativeComponents for SdkShell {
    fn set_refreshing(&self, webtag: &str, refreshing: bool) -> bool {
        crate::pull_to_refresh::set_page_refreshing(webtag, refreshing)
    }

    fn page_pull(&self, webtag: &str, pull: PagePull) {
        crate::pull_to_refresh::page_pull(webtag, pull);
    }

    fn pull_indicator(&self, webtag: &str) -> Option<PullRefreshIndicator> {
        crate::pull_to_refresh::indicator(webtag)
    }
}

#[cfg(feature = "shell-chrome")]
impl WindowsAutomationProbe for SdkShell {
    fn chrome_elements(
        &self,
        window: isize,
        reveal_tabs: bool,
    ) -> (Vec<lingxia_platform::traits::gesture::ChromeElement>, bool) {
        crate::window_host::chrome_elements_for_window(window, reveal_tabs)
    }
}
