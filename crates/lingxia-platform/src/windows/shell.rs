//! The one Windows shell object and the runtime's event sink.
//!
//! `lingxia-platform` cannot see `lingxia-windows-sdk` or the facade, so each
//! registers one object here at startup instead of filling handler slots. The
//! methods are sync and object-safe: the shell runs on the Win32 message-loop
//! thread and completes through the callback it is handed.

use std::sync::{Arc, OnceLock};

use lingxia_shell::{ResolvedShellSidebarAction, ShellPin};
use lingxia_surface::{LayoutPresentationPlan, WebTag};
use lingxia_windows_contract::WindowsAsidePanelEvent;

use super::app::WindowsTrayChange;
use super::pull_to_refresh::PagePull;
use super::surface::WindowsUrlSurfaceWebTag;
use crate::traits::PlatformFuture;
use crate::traits::app_runtime::{OpenUrlRequest, Opened};
use crate::traits::gesture::{ChromeElement, PullRefreshIndicator};
use crate::traits::ui::{ManagedSurfaceCompletion, SurfaceRequest};
use lingxia_error::Error;

/// How the wait for a page's WebView ended.
pub enum PageWebViewOutcome {
    Ready,
    /// The page closed first.
    Gone,
    Failed(String),
}

/// What a Windows host that shows lxapps draws, beyond what the platform does itself.
pub trait WindowsShell: Send + Sync + 'static {
    /// Repaint `appid`'s navbar and tab bar soon; several requests may coalesce.
    fn request_chrome_sync(&self, appid: &str);
    /// Repaint `appid`'s chrome now and call `done` with whether it was applied.
    fn apply_page_chrome(&self, appid: &str, done: Box<dyn FnOnce(bool) + Send>);
    /// The capsule's rect as the Page Chrome JSON (`{width,height,top,right,bottom,left}`),
    /// or `None` when the host draws no capsule.
    fn capsule_rect(&self, appid: &str) -> Option<String>;
    /// Points `appid`'s page keeps clear under a tab bar floating over it, or `None` when none
    /// does.
    fn floating_tab_bar_inset(&self, appid: &str) -> Option<f64>;
    /// The app opens `appid` in the main area. `newly_shown`: it was not there before, and brings
    /// the window in front once it shows. Otherwise only a press of the user's does.
    fn activate_main(&self, appid: &str, newly_shown: bool);
    /// The page of `appid` is in the main area now, by an open or a navigation.
    fn main_shown(&self, appid: &str);
    /// The app opened an lxapp in the side panel, and it shows there: `newly_shown`, or before
    /// that already.
    fn aside_shown(&self, newly_shown: bool);
    /// The shared layout plan, after the platform placed its own surfaces.
    fn present_layout(&self, plan: &LayoutPresentationPlan);
    /// `Some` when the shell kept the request in the app (a browser tab); `None` hands
    /// it to the OS.
    fn open_url(&self, request: &OpenUrlRequest) -> Result<Option<Opened>, Error>;
    fn close_tab(&self, tab_id: &str) -> bool;
    fn activate_tab(&self, tab_id: String) -> PlatformFuture;
    /// Call `done` once it is known whether the page behind `webtag` has its WebView.
    fn await_page_webview(&self, webtag: WebTag, done: Box<dyn FnOnce(PageWebViewOutcome) + Send>);
    /// An automation run began or ended: see [`super::automation_holds_screen`].
    fn automation_hold_changed(&self);
    /// The product's light/dark setting moved.
    fn color_mode_changed(&self);
    /// The host's theme or the contrast moved.
    fn host_roles_changed(&self);
    /// The home page's first frame is ready: reveal the window.
    fn lift_launch_face(&self);
    fn exit(&self);
    /// Exit as the user or the app asks to; the shell may ask the user first about what that ends.
    fn request_exit(&self) {
        self.exit();
    }

    fn tray(&self) -> Option<&dyn WindowsTray>;
    fn switcher(&self) -> Option<&dyn WindowsSwitcher>;
    fn managed_surfaces(&self) -> Option<&dyn WindowsManagedSurfaces>;
    fn native_components(&self) -> Option<&dyn WindowsNativeComponents>;
    fn automation(&self) -> Option<&dyn WindowsAutomationProbe>;
}

/// The notify icon.
pub trait WindowsTray: Send + Sync {
    /// `items_json` is the array `lx.control.tray.menu.replace` produced.
    fn set_menu(&self, items_json: &str);
    /// Whether the item shows the change: `false` while it is hidden.
    fn apply_change(&self, change: WindowsTrayChange) -> Result<bool, Error>;
    /// Deliver a left click to JS instead of the tray's configured action.
    fn set_click_intercept(&self, intercept: bool);
    /// Show the post-download update prompt; `false` when the tray cannot take it.
    fn present_update_ready(&self) -> bool;
}

/// The sidebar switcher of the shell window.
pub trait WindowsSwitcher: Send + Sync {
    fn set_sidebar_actions(&self, items: &[ResolvedShellSidebarAction]) -> bool;
    fn set_pins(&self, items: &[ShellPin]) -> bool;
    /// The shell's own drag path, run for the API. `edge` is empty for the default.
    fn move_region(&self, appid: &str, to_main: bool, edge: &str) -> bool;
    /// `appid` was hidden: drop any main activation still pending for it.
    fn app_hidden(&self, appid: &str);
}

/// Panels whose content the host owns.
pub trait WindowsManagedSurfaces: Send + Sync {
    fn set_visible(
        &self,
        surface_id: &str,
        visible: bool,
        role: &str,
        edge: &str,
        done: ManagedSurfaceCompletion,
    ) -> bool;
    fn close(&self, surface_id: &str, capability: &str, role: &str) -> bool;
    fn open_native(
        &self,
        surface_id: &str,
        capability: &str,
        instance_key: Option<&str>,
        role: &str,
        edge: &str,
        done: ManagedSurfaceCompletion,
    ) -> bool;
    /// An aside panel event the platform does not handle itself.
    fn aside_event(&self, event: WindowsAsidePanelEvent);
}

/// Native components drawn over pages.
pub trait WindowsNativeComponents: Send + Sync {
    /// Whether the page's refresh indicator took the state.
    fn set_refreshing(&self, webtag: &str, refreshing: bool) -> bool;
    /// A step of a pull on a page that measures its own.
    fn page_pull(&self, webtag: &str, pull: PagePull);
    /// `None` when the page has no indicator.
    fn pull_indicator(&self, webtag: &str) -> Option<PullRefreshIndicator>;
}

/// What automation reads from the shell's own chrome.
pub trait WindowsAutomationProbe: Send + Sync {
    /// Chrome of host window `window`, in client pixels. With `reveal_tabs` a collapsed
    /// sidebar is asked to show its tabs; the flag is true while that reveal runs.
    fn chrome_elements(&self, window: isize, reveal_tabs: bool) -> (Vec<ChromeElement>, bool);
}

/// What the platform reports to the runtime. Installed by the facade.
pub trait WindowsRuntimeEvents: Send + Sync + 'static {
    fn surface_closed(&self, surface_id: &str, reason: &str);
    /// Dispose a surface's content page instance, which closes its window.
    fn surface_disposed(&self, page_instance_id: &str, reason: &str);
    /// Whether the page instance took the transition; it may not be mounted yet.
    fn page_visibility(&self, page_instance_id: &str, visible: bool) -> bool;
    /// `hide_lxapp` hid the session's windows. Windows has no native close ack.
    fn app_hidden(&self, appid: &str, session_id: u64);
    /// The WebView a URL surface shows.
    fn url_surface(&self, request: &SurfaceRequest) -> Option<WindowsUrlSurfaceWebTag>;
    fn toast_activated(&self, token: &str);
}

static SHELL: OnceLock<Arc<dyn WindowsShell>> = OnceLock::new();
static RUNTIME_EVENTS: OnceLock<Arc<dyn WindowsRuntimeEvents>> = OnceLock::new();

/// Install the host's shell. Must run before the first lxapp shows; only once.
pub fn install_windows_shell(shell: Arc<dyn WindowsShell>) -> Result<(), Error> {
    SHELL
        .set(shell)
        .map_err(|_| Error::invalid_state("a Windows shell is already installed".to_string()))
}

/// Install the runtime's event sink. Only once.
pub fn install_windows_runtime_events(events: Arc<dyn WindowsRuntimeEvents>) -> Result<(), Error> {
    RUNTIME_EVENTS.set(events).map_err(|_| {
        Error::invalid_state("Windows runtime events are already installed".to_string())
    })
}

pub(crate) fn shell() -> Option<&'static dyn WindowsShell> {
    SHELL.get().map(|shell| shell.as_ref())
}

pub(crate) fn runtime_events() -> Option<&'static dyn WindowsRuntimeEvents> {
    RUNTIME_EVENTS.get().map(|events| events.as_ref())
}

pub(crate) fn no_shell() -> Error {
    Error::not_supported("no Windows shell is installed".to_string())
}

/// The error for a shell without `part`.
pub(crate) fn no_part(part: &str) -> Error {
    match shell() {
        Some(_) => Error::not_supported(format!("this Windows shell has no {part}")),
        None => no_shell(),
    }
}

pub(crate) fn tray() -> Result<&'static dyn WindowsTray, Error> {
    shell()
        .and_then(|shell| shell.tray())
        .ok_or_else(|| no_part("tray"))
}

pub(crate) fn switcher() -> Result<&'static dyn WindowsSwitcher, Error> {
    shell()
        .and_then(|shell| shell.switcher())
        .ok_or_else(|| no_part("switcher"))
}

pub(crate) fn managed_surfaces() -> Result<&'static dyn WindowsManagedSurfaces, Error> {
    shell()
        .and_then(|shell| shell.managed_surfaces())
        .ok_or_else(|| no_part("managed surfaces"))
}

pub(crate) fn native_components() -> Result<&'static dyn WindowsNativeComponents, Error> {
    shell()
        .and_then(|shell| shell.native_components())
        .ok_or_else(|| no_part("native components"))
}

pub(crate) fn automation() -> Option<&'static dyn WindowsAutomationProbe> {
    shell().and_then(|shell| shell.automation())
}
