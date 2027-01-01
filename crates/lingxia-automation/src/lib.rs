//! In-process UI/runtime automation JS API for LingXia lxapps.
//!
//! Exposes `lx.automation()` — a stable root whose `lxapp([appid])` selector
//! returns one lxapp driver. Host-only managers and surfaces enforce their
//! privilege when used; callers do not select an internal privilege tier.

// The test clock needs a host run to own its lease; without the runtime the
// driver exists but every call rejects.
#[cfg(feature = "runtime")]
mod clock;
#[cfg(not(feature = "runtime"))]
#[path = "clock/unavailable.rs"]
mod clock;
#[cfg(feature = "desktop")]
mod desktop;
// Dialogs are watched for a spec of a host run; without the runtime the
// driver exists but every call rejects.
#[cfg(feature = "webview")]
mod browser;
#[cfg(feature = "webview")]
mod browser_driver;
#[cfg(feature = "runtime")]
mod dialogs;
#[cfg(not(feature = "runtime"))]
#[path = "dialogs/unavailable.rs"]
mod dialogs;
mod error;
pub use error::set_app_foreground;
mod gesture;
pub mod gpu;
mod host;
mod info;
mod input;
mod js_payload;
#[cfg(feature = "runtime")]
mod language;
mod nav;
// Test network routes need a host run to own them; without the runtime the
// driver exists but every call rejects.
#[cfg(feature = "runtime")]
use lingxia_network_dev as network;
#[cfg(not(feature = "runtime"))]
#[path = "network/unavailable.rs"]
mod network;
mod page;
mod page_events;
mod plugin;
// Profile rollback needs a host run that owns an isolated profile; without
// the runtime the driver exists but every call rejects.
#[cfg(feature = "runtime")]
mod profile;
#[cfg(not(feature = "runtime"))]
#[path = "profile/unavailable.rs"]
mod profile;
mod resolve;
#[cfg(feature = "runtime")]
pub mod runtime;
mod sensors;
mod shell;
pub(crate) mod system;
#[cfg(feature = "system-answer")]
pub use sensors::{Act as SensorAct, act_dev as act_on_sensors, reset_dev as reset_sensors};
#[cfg(feature = "system-answer")]
pub use system::book_dev;
mod terminal;
#[cfg(feature = "runtime")]
mod view_env;

use lxapp::host::AppResourceGrant;
use lxapp::{LxApp, lx};
use rong::{
    Class, HostError, JSContext, JSFunc, JSObject, JSResult, JSValue, RongJSError,
    function::Optional, js_class, js_method,
};
use std::sync::{Arc, OnceLock, Weak};

/// Operate on the calling lxapp itself.
const PRIV_AUTOMATION: &str = "automation";
/// Cross-lxapp, browser, and host-window input.
const PRIV_HOST: &str = "host";

/// Build a JS-facing automation error; its stable code comes from
/// [`error::code_for`].
pub(crate) fn auto_err(msg: impl AsRef<str>) -> RongJSError {
    let msg = msg.as_ref();
    error::coded(error::code_for(msg), msg).into()
}

fn require_privilege(app: &LxApp, id: &str) -> JSResult<()> {
    let grant = match id {
        PRIV_AUTOMATION => AppResourceGrant::Automation,
        PRIV_HOST => AppResourceGrant::AutomationHost,
        _ => {
            return Err(crate::error::internal(format!(
                "unknown automation privilege: {id}"
            )));
        }
    };
    if app.has_resource_grant(grant) {
        Ok(())
    } else {
        Err(error::coded(
            error::E_AUTOMATION_PRIVILEGE,
            format!(
                "{id}_privilege_required: requires a host privilege grant and a sealed native grant"
            ),
        )
        .into())
    }
}

/// Revalidate a retained host-tier driver against the context that invokes it.
/// This makes every handle fail as soon as its owning lxapp session closes.
pub(crate) fn require_host_context(ctx: &JSContext) -> JSResult<()> {
    if let Some(authority) = host_automation_authority(ctx) {
        return authority.check();
    }
    let app = LxApp::from_ctx(ctx)?;
    require_privilege(&app, PRIV_HOST)
}

pub(crate) fn require_target_context(ctx: &JSContext, target: &Arc<LxApp>) -> JSResult<()> {
    if let Some(authority) = host_automation_authority(ctx) {
        return authority.check();
    }
    let caller = LxApp::from_ctx(ctx)?;
    if Arc::ptr_eq(&caller, target) && caller.session_id() == target.session_id() {
        require_privilege(&caller, PRIV_AUTOMATION)
    } else {
        require_privilege(&caller, PRIV_HOST)
    }
}

/// Sealed marker for an isolated context created by `AutomationRuntime`.
/// Every driver call of the context passes [`Self::check`], so revoking the
/// run's authority refuses them all.
#[derive(Clone)]
pub(crate) struct HostAutomationAuthority {
    #[cfg(feature = "runtime")]
    run: Arc<runtime::authority::RunAuthority>,
}

impl HostAutomationAuthority {
    fn check(&self) -> JSResult<()> {
        #[cfg(feature = "runtime")]
        if let Some(reason) = self.run.revoked() {
            return Err(error::coded(
                error::E_AUTOMATION_PRIVILEGE,
                format!("automation access of this run was revoked: {reason}"),
            )
            .into());
        }
        Ok(())
    }
}

static NATIVE_TERMINAL_AUTHORITY: OnceLock<
    lxapp::terminal_automation::TerminalAutomationAuthority,
> = OnceLock::new();

/// Install terminal access issued by the native host bootstrap. An isolated
/// automation context carries only its private marker; it cannot mint this
/// process capability itself.
#[doc(hidden)]
pub fn __install_native_terminal_authority(
    authority: lxapp::terminal_automation::TerminalAutomationAuthority,
) -> bool {
    NATIVE_TERMINAL_AUTHORITY.set(authority).is_ok()
}

pub(crate) fn native_terminal_authority()
-> Option<&'static lxapp::terminal_automation::TerminalAutomationAuthority> {
    NATIVE_TERMINAL_AUTHORITY.get()
}

#[cfg(feature = "runtime")]
fn attach_host_automation_authority(ctx: &JSContext, run: Arc<runtime::authority::RunAuthority>) {
    ctx.set_state(HostAutomationAuthority { run });
}

pub(crate) fn host_automation_authority(ctx: &JSContext) -> Option<&HostAutomationAuthority> {
    ctx.get_state::<HostAutomationAuthority>()
}

/// The stable root returned by `lx.automation()`. It carries no authority by
/// itself; each driver method checks the privilege for the capability it uses.
#[js_class(clone)]
pub(crate) struct JSAutomation {
    lxapp: Weak<LxApp>,
    /// True when created from trusted host authority: no owner lxapp exists.
    host_runtime: bool,
}

impl JSAutomation {
    pub(crate) fn new(lxapp: &Arc<LxApp>) -> Self {
        Self {
            lxapp: Arc::downgrade(lxapp),
            host_runtime: false,
        }
    }

    fn host_runtime() -> Self {
        Self {
            lxapp: Weak::new(),
            host_runtime: true,
        }
    }

    fn owner(&self) -> JSResult<Arc<LxApp>> {
        if self.host_runtime {
            return Err(crate::error::invalid_state(
                "a host automation run has no calling lxapp",
            ));
        }
        resolve::upgrade(&self.lxapp)
    }

    /// Checked by `lxapp(appid)`. The host-tier properties below do not call
    /// it: reading them always returns the driver, and each driver method
    /// re-checks the calling context and rejects with
    /// `E_AUTOMATION_PRIVILEGE`, so enumerating or logging the root never
    /// throws.
    fn require_host(&self) -> JSResult<()> {
        if self.host_runtime {
            return Ok(());
        }
        let owner = self.owner()?;
        require_privilege(&owner, PRIV_HOST)
    }
}

#[js_class(rename = "Automation")]
impl JSAutomation {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into())
    }

    /// Select the calling/current lxapp, or an explicit app id. Explicit
    /// cross-app selection requires the host privilege.
    #[js_method]
    fn lxapp(&self, ctx: JSContext, appid: Optional<String>) -> JSResult<JSObject> {
        let app = match appid.0 {
            Some(appid) => {
                self.require_host()?;
                resolve::resolve_lxapp_by_id(&appid)?
            }
            None if self.host_runtime => resolve::resolve_lxapp_by_id("current")?,
            None => {
                let owner = self.owner()?;
                require_privilege(&owner, PRIV_AUTOMATION)?;
                owner
            }
        };
        Ok(Class::lookup::<info::JSLxAppDriver>(&ctx)?.instance(info::JSLxAppDriver::new(&app)))
    }

    /// Cross-lxapp lifecycle manager. Selection for page/nav/eval goes through
    /// [`JSAutomation::lxapp`].
    #[js_method(getter, enumerable)]
    fn lxapps(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<host::JSLxAppManager>(&ctx)?.instance(host::JSLxAppManager::new()))
    }

    #[js_method(getter, enumerable)]
    fn browser(&self, ctx: JSContext) -> JSResult<JSObject> {
        #[cfg(feature = "webview")]
        {
            Ok(Class::lookup::<browser_driver::JSBrowserDriver>(&ctx)?
                .instance(browser_driver::JSBrowserDriver::new()))
        }
        #[cfg(not(feature = "webview"))]
        {
            let _ = ctx;
            Err(auto_err("E_NOT_SUPPORTED: host was built without WebView"))
        }
    }

    /// Persisted host-shell shortcuts. This is automation setup/inspection,
    /// not an lxapp-facing shell customization API.
    #[js_method(getter, enumerable)]
    fn shell(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<shell::JSShellDriver>(&ctx)?.instance(shell::JSShellDriver::new()))
    }

    /// Session-less local-OS desktop automation (`lxdev desktop`). Beyond the
    /// app sandbox, it drives the whole OS, so it is available only to a
    /// trusted host automation runtime or an explicitly enabled dev host.
    #[js_method(getter, enumerable)]
    fn desktop(&self, ctx: JSContext) -> JSResult<JSObject> {
        #[cfg(feature = "desktop")]
        {
            Ok(Class::lookup::<desktop::JSDesktopDriver>(&ctx)?
                .instance(desktop::JSDesktopDriver::new()))
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = ctx;
            Err(crate::error::not_supported(
                "desktop automation is not built into this host",
            ))
        }
    }

    /// Native terminal workspace state and pane actions. Like desktop
    /// automation, this is a dev/test host capability, never an lxapp-facing
    /// terminal settings API.
    #[js_method(getter, enumerable)]
    fn terminal(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<terminal::JSTerminalDriver>(&ctx)?
            .instance(terminal::JSTerminalDriver::new()))
    }

    #[js_method(getter, enumerable)]
    fn device(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<host::JSDeviceDriver>(&ctx)?.instance(host::JSDeviceDriver::new()))
    }

    /// Pose and shake the device for its sensors, in a host run only.
    #[js_method(getter, enumerable)]
    fn sensors(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<sensors::JSSensorDriver>(&ctx)?.instance(sensors::JSSensorDriver {}))
    }

    /// Native plugin pages. The owner's Logic needs `automation`, any other lxapp `host`.
    #[js_method(getter, enumerable)]
    fn plugin(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<plugin::JSPluginDriver>(&ctx)?.instance(plugin::JSPluginDriver::new()))
    }

    /// Page failures recorded during a host test run; every call rejects outside one.
    #[js_method(getter, enumerable, rename = "pageEvents")]
    fn page_events(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<page_events::JSPageEventDriver>(&ctx)?
            .instance(page_events::JSPageEventDriver::new()))
    }
}

/// `lx.automation()` has one shape in Logic and host automation contexts. The
/// factory itself grants nothing; selectors enforce their own privileges.
fn make_automation(ctx: JSContext, options: Optional<JSValue>) -> JSResult<JSObject> {
    if options.0.is_some() {
        return Err(crate::error::invalid_arg(
            "lx.automation() takes no options",
        ));
    }

    if let Ok(lxapp) = LxApp::from_ctx(&ctx) {
        return Ok(Class::lookup::<JSAutomation>(&ctx)?.instance(JSAutomation::new(&lxapp)));
    }

    if let Some(authority) = host_automation_authority(&ctx) {
        authority.check()?;
        return Ok(Class::lookup::<JSAutomation>(&ctx)?.instance(JSAutomation::host_runtime()));
    }

    Err(crate::error::invalid_state(
        "lx.automation() requires an lxapp logic context or trusted host automation context",
    ))
}

/// Register the automation classes and the `lx.automation` factory on a
/// context. Used by the lxapp logic extension below and by isolated host
/// automation programs, whose contexts are not lxapp logic contexts.
pub fn init_automation_context(ctx: &JSContext) -> JSResult<()> {
    // The network drivers answer to this crate's privileges and error codes.
    #[cfg(feature = "runtime")]
    network::set_policy(network::Policy {
        error: |msg| auto_err(msg),
        authorize: require_target_context,
    });
    ctx.register_hidden_class::<JSAutomation>()?;
    ctx.register_hidden_class::<page::JSPageDriver>()?;
    ctx.register_hidden_class::<page::JSFeedbackDriver>()?;
    ctx.register_hidden_class::<system::JSSystemDriver>()?;
    ctx.register_hidden_class::<system::JSSystemDocuments>()?;
    ctx.register_hidden_class::<input::JSPagePointer>()?;
    ctx.register_hidden_class::<input::JSPageKey>()?;
    ctx.register_hidden_class::<gesture::JSPageGesture>()?;
    ctx.register_hidden_class::<nav::JSNavDriver>()?;
    ctx.register_hidden_class::<network::JSNetworkDriver>()?;
    ctx.register_hidden_class::<network::JSMockDriver>()?;
    #[cfg(feature = "runtime")]
    ctx.register_hidden_class::<network::JSNetworkRoute>()?;
    #[cfg(feature = "runtime")]
    ctx.register_hidden_class::<network::JSScenario>()?;
    ctx.register_hidden_class::<profile::JSProfileDriver>()?;
    ctx.register_hidden_class::<clock::JSClockDriver>()?;
    ctx.register_hidden_class::<dialogs::JSDialogDriver>()?;
    ctx.register_hidden_class::<info::JSLxAppDriver>()?;
    ctx.register_hidden_class::<host::JSLxAppManager>()?;
    ctx.register_hidden_class::<host::JSDeviceDriver>()?;
    ctx.register_hidden_class::<sensors::JSSensorDriver>()?;
    #[cfg(feature = "webview")]
    {
        ctx.register_hidden_class::<browser_driver::JSBrowserDriver>()?;
        ctx.register_hidden_class::<browser_driver::JSBrowserCookies>()?;
        ctx.register_hidden_class::<browser_driver::JSBrowserConsole>()?;
    }
    ctx.register_hidden_class::<shell::JSShellDriver>()?;
    ctx.register_hidden_class::<page_events::JSPageEventDriver>()?;
    ctx.register_hidden_class::<plugin::JSPluginDriver>()?;
    ctx.register_hidden_class::<plugin::JSNativePluginPageHandle>()?;
    ctx.register_hidden_class::<plugin::JSWebFlow>()?;
    ctx.register_hidden_class::<terminal::JSTerminalDriver>()?;
    #[cfg(feature = "desktop")]
    {
        ctx.register_hidden_class::<desktop::JSDesktopDriver>()?;
        ctx.register_hidden_class::<desktop::JSDesktopWindow>()?;
        ctx.register_hidden_class::<desktop::JSDesktopPointer>()?;
        ctx.register_hidden_class::<desktop::JSDesktopKey>()?;
        ctx.register_hidden_class::<desktop::JSDesktopClipboard>()?;
        ctx.register_hidden_class::<desktop::JSDesktopAx>()?;
        ctx.register_hidden_class::<desktop::JSDesktopWait>()?;
        ctx.register_hidden_class::<desktop::JSDesktopApp>()?;
        ctx.register_hidden_class::<desktop::JSDesktopProcess>()?;
    }
    lx::register_js_api(ctx, "automation", JSFunc::new(ctx, make_automation)?)?;
    Ok(())
}

struct AutomationExtension;

impl lx::LxLogicExtension for AutomationExtension {
    fn init(&self, ctx: &JSContext) -> JSResult<()> {
        init_automation_context(ctx)?;
        // Only hosts that can run test programs can have routes to consult.
        #[cfg(feature = "runtime")]
        if let Err(err) = network::install_logic_fetch_interceptor(ctx) {
            log::warn!("test network routing unavailable in this Logic context: {err}");
        }
        #[cfg(feature = "runtime")]
        if let Err(err) = network::install_logic_native_mocks(ctx) {
            log::warn!("native mocks unavailable in this Logic context: {err}");
        }
        #[cfg(feature = "runtime")]
        if let Err(err) = clock::install_logic_clock(ctx) {
            log::warn!("test clock unavailable in this Logic context: {err}");
        }
        Ok(())
    }
}

/// Register the automation runtime. Call once at process bootstrap, before any
/// LxApp JS context is created (same timing as `register_logic_runtime`).
pub fn register_automation_runtime() {
    lx::register_logic_extension(Box::new(AutomationExtension));
    #[cfg(feature = "runtime")]
    dialogs::register_hook();
    #[cfg(feature = "system-answer")]
    system::shown::register_presenter();
    // Installed at bootstrap so host traffic before the first recording shows too.
    #[cfg(feature = "runtime")]
    network::observer::install();
    // Every native call then passes the lxapp's mocks before its host route.
    #[cfg(feature = "runtime")]
    lxapp::host::register_native_mock_hook(Box::new(network::NativeMocks {
        embed_web_flow: plugin::embed_from_js,
    }));
    // And every GPU page `fetch` of an http(s) URL its routes and mocks, before the HTTP store.
    #[cfg(feature = "runtime")]
    lxapp::host::register_view_fetch_hook(Box::new(network::ViewFetches));
    // `Rong.SSE` can only be wrapped before lxapp freezes `Rong`.
    #[cfg(feature = "runtime")]
    lx::register_rong_member_wrapper("SSE", network::wrap_logic_sse);
}

#[cfg(all(test, feature = "runtime"))]
mod authority_tests {
    use super::*;

    #[test]
    fn a_revoked_run_refuses_every_driver_check() {
        let run = Arc::new(runtime::authority::RunAuthority::default());
        let authority = HostAutomationAuthority { run: run.clone() };
        assert!(authority.check().is_ok());
        run.revoke("the spec was abandoned".into());
        let error = authority.check().unwrap_err().to_string();
        assert!(error.contains("revoked: the spec was abandoned"), "{error}");
    }
}
