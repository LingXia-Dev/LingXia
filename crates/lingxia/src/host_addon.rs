use crate::LxApp;
use crate::host::NativeDevtoolsAuthority;
use crate::host::NativeHostRuntimeAuthority;
use std::any::Any;
use std::sync::{Arc, Mutex, OnceLock};

/// Host lifecycle extension points that can register additional runtime behavior.
pub trait HostAddon: Send + Sync {
    /// Registers product CLI commands before command-line arguments are parsed.
    ///
    /// This runs before runtime initialization, so it must only publish command
    /// definitions. Register the matching in-app control handlers from
    /// [`Self::install_host_apis`].
    fn install_product_cli(&self, _cli: &mut crate::product_cli::ProductCli) {}
    /// Runs before LingXia initialization begins.
    fn before_init(&self) {}
    /// Contributes immutable Settings target metadata before any lxapp,
    /// AppService, WebView, or document session is created.
    fn configure_static_settings_targets(&self, _catalog: &mut crate::StaticSettingsTargetCatalog) {
    }
    /// Installs callbacks only for NativeAction ids declared in the static
    /// Settings target catalog. The registrar is sealed before runtime starts.
    fn install_native_settings_actions(
        &self,
        _registrar: &mut crate::NativeSettingsActionRegistrar,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Declares host-registered `{ kind: 'route' }` locations a notification,
    /// a menu item, or the tray may name. Page and app targets need no
    /// registration. The registry is sealed before the runtime starts, so
    /// nothing installed later — and nothing a payload carries — can add one.
    fn install_navigation_routes(
        &self,
        _routes: &mut crate::navigation::NavigationRoutes,
    ) -> Result<(), String> {
        Ok(())
    }
    /// Registers what a click on a link in the terminal opens. Nothing is a link until it is
    /// registered here. A build without the terminal never calls it.
    fn install_terminal_links(&self, _links: &mut crate::terminal::Links) -> Result<(), String> {
        Ok(())
    }
    /// Decides what terminals run and what their programs may do, and hears what happens in them.
    /// A build without the terminal never calls it.
    fn install_terminal_hooks(&self, _hooks: &mut crate::terminal::Hooks) -> Result<(), String> {
        Ok(())
    }
    /// Registers JS logic extensions; a build without Logic never calls it.
    fn install_logic_extensions(&self) {}
    /// Hands the addon the launcher that starts an lxapp's Logic with no page, once, before
    /// the runtime serves requests; keep it to call later. A build without Logic never calls it.
    fn install_logic_launcher(&self, _launcher: LogicLauncher) {}
    /// Registers native host APIs before the runtime starts serving requests.
    fn install_host_apis(&self) {}
    /// Assign the privileged resources this native product approves for a
    /// newly created session. The authority is sealed after this callback
    /// returns and is never reachable from bridge payloads.
    ///
    /// Runs exactly once per session, either while that session's creation lock
    /// is held or on the task that lands its permission snapshot: decide from
    /// the authority alone. Opening, restarting, or closing an lxapp from here
    /// deadlocks, and a slow registry can reach this after the user closed the
    /// lxapp — so never prompt or block on a person here. Sealing a closed
    /// session grants nothing; `has_resource_grant` still refuses it.
    fn issue_app_resource_grants(&self, _authority: &mut NativeHostRuntimeAuthority<'_>) {}
    /// Assign devtools-only automation resources to one newly created session; a product
    /// build never calls it.
    fn issue_devtools_app_resource_grants(&self, _authority: &mut NativeDevtoolsAuthority<'_>) {}
    /// Picks the campaign screen shown after this cold start's launch face,
    /// with a countdown the user can skip.
    ///
    /// Runs once the runtime is up, not on the cold-start path, so reading a
    /// file or checking a clock here costs the launch nothing — but an answer
    /// that arrives after the launch face lifts is dropped, so this is not
    /// the place to wait on a network. Choose only among assets already on
    /// disk; hand any downloading to [`crate::spawn`], which lands it in time
    /// for a later launch.
    fn select_campaign(&self, _launch: &crate::splash::Launch) -> crate::splash::CampaignChoice {
        crate::splash::CampaignChoice::default()
    }

    /// Runs after LingXia initialization succeeds.
    fn after_init(&self) {}
    /// Starts long-lived services after the host runtime is warmed up.
    fn start_services(&self) {}
    /// Whether the declared agent control opens at launch: return the access the user saved
    /// in the product's settings. Closed until the user turns it on; a host without the
    /// capability never asks.
    fn local_control_at_launch(&self) -> bool {
        false
    }
}

/// Whether an addon opens the declared agent control at launch.
#[doc(hidden)]
pub fn __local_control_at_launch() -> bool {
    snapshot_host_addons()
        .iter()
        .any(|addon| addon.local_control_at_launch())
}

static HOST_ADDONS: OnceLock<Mutex<Vec<Arc<dyn HostAddon>>>> = OnceLock::new();
static HOST_ROUTES: Mutex<Vec<fn()>> = Mutex::new(Vec::new());
static HOSTS: Mutex<Vec<Arc<dyn Any + Send + Sync>>> = Mutex::new(Vec::new());

fn host_addons() -> &'static Mutex<Vec<Arc<dyn HostAddon>>> {
    HOST_ADDONS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers a host addon for future LingXia initialization cycles.
pub fn register_host_addon(addon: Box<dyn HostAddon>) {
    let mut installed = host_addons()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    installed.push(Arc::from(addon));
}

/// `lingxia::host!`: the crate's generated route registry, installed before any addon's
/// [`HostAddon::install_host_apis`], and its addon, which routes reach as [`Host<A>`].
#[doc(hidden)]
pub fn __register_host<A: HostAddon + 'static>(addon: A, install_routes: fn()) {
    HOST_ROUTES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(install_routes);
    let addon = Arc::new(addon);
    HOSTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(addon.clone());
    host_addons()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(addon);
}

/// A route's `&A`: the addon passed to `lingxia::host!(A)`, so host-wide state lives on it.
pub struct Host<A: HostAddon + 'static>(Arc<A>);

impl<A: HostAddon + 'static> Host<A> {
    #[doc(hidden)]
    pub fn __acquire(invocation: &crate::host::HostInvocationContext) -> crate::Result<Self> {
        #[cfg(feature = "testing")]
        if let Some(addon) = invocation.lxapp().__test_value::<A>() {
            return Ok(Self(addon));
        }
        #[cfg(not(feature = "testing"))]
        let _ = invocation;
        Self::registered()
    }

    /// The addon `lingxia::host!` registered.
    fn registered() -> crate::Result<Self> {
        HOSTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .find_map(|host| Arc::clone(host).downcast::<A>().ok())
            .map(Self)
            .ok_or_else(|| {
                crate::Error::not_found(format!(
                    "Host<{}>: no `lingxia::host!` registered it",
                    std::any::type_name::<A>()
                ))
            })
    }
}

impl<A: HostAddon + 'static> Clone for Host<A> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<A: HostAddon + 'static> std::ops::Deref for Host<A> {
    type Target = A;

    fn deref(&self) -> &A {
        &self.0
    }
}

/// Checks a route's `Host<A>` against the addon `lingxia::host!` names.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`Host<{A}>` does not name the addon passed to `lingxia::host!`",
    label = "`lingxia::host!` names `{Self}`"
)]
pub trait __HostAddonIs<A> {}

impl<A: HostAddon> __HostAddonIs<A> for A {}

/// What `lingxia::routes!()` names: a library crate's routes serve whichever host links
/// them, so their `Host<A>` resolves when called.
impl<A> __HostAddonIs<A> for dyn Any {}

/// A host crate's whole registration, written once in its `lib.rs`:
/// `lingxia::host!(AppHostAddon);`, or with its value, `lingxia::host!(AppHostAddon::new())`
/// or `lingxia::host!(AppHostAddon { .. })`.
///
/// Installs every `#[lingxia::native]` route in the crate (the registry its `build.rs`
/// writes with `lingxia_native_codegen::build()`), those of every native extension among its
/// dependencies (found by that build script, no listing), then those of each library crate in
/// `routes = [notes_core, ..]` (each declares `lingxia::routes!()`), registers the addon, and
/// exports the entrypoint each platform SDK calls. Harmony's needs `napi-derive-ohos` in the
/// crate. It also installs what the crate's `lingxia-control-runtime` features turn on: the
/// `lingxia dev` session bridge or the product's local control.
/// The leading name is the addon's type: a route's `Host<A>` must name it.
#[macro_export]
macro_rules! host {
    ($addon:ident $(, routes = [$($krate:ident),* $(,)?])? $(,)?) => {
        $crate::host!(@host $addon, ($addon), [$($($krate),*)?]);
    };
    ($addon:ident :: $ctor:ident ($($args:tt)*) $(, routes = [$($krate:ident),* $(,)?])? $(,)?) => {
        $crate::host!(@host $addon, ($addon::$ctor($($args)*)), [$($($krate),*)?]);
    };
    ($addon:ident { $($fields:tt)* } $(, routes = [$($krate:ident),* $(,)?])? $(,)?) => {
        $crate::host!(@host $addon, ($addon { $($fields)* }), [$($($krate),*)?]);
    };
    (@host $addon:ident, ($value:expr), [$($krate:ident),*]) => {
        include!(concat!(env!("OUT_DIR"), "/lingxia_native_handlers.rs"));

        #[doc(hidden)]
        #[allow(dead_code)]
        pub(crate) type __LingxiaHostAddon = $addon;

        #[cfg(target_os = "android")]
        pub use $crate::android::*;
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        pub use $crate::apple::*;
        #[cfg(target_env = "ohos")]
        pub use $crate::harmony::*;

        #[doc(hidden)]
        pub fn __lingxia_register_host() {
            static REGISTER: ::std::sync::Once = ::std::sync::Once::new();
            REGISTER.call_once(|| {
                // The dev session or the product's agent control, as this build's features say.
                ::lingxia_control_runtime::install_host_services();
                let addon: $addon = $value;
                $crate::__register_host(addon, __lingxia_install_routes)
            });
        }

        /// This crate's routes, each linked native extension's, then each listed crate's;
        /// `lingxia::test_host!` installs them too.
        #[doc(hidden)]
        pub fn __lingxia_install_routes() {
            static INSTALLED: ::std::sync::Once = ::std::sync::Once::new();
            INSTALLED.call_once(|| {
                __lingxia_native::install();
                __lingxia_extensions::install();
                $crate::host::register_linked_extensions(__lingxia_extensions::LINKED);
                $(::$krate::__lingxia_install_routes();)*
            });
        }

        #[cfg(any(target_os = "ios", target_os = "macos"))]
        #[unsafe(no_mangle)]
        pub extern "C" fn lingxia_register_host_addon() {
            __lingxia_register_host();
        }

        #[cfg(target_os = "android")]
        #[unsafe(no_mangle)]
        pub extern "system" fn Java_com_lingxia_app_NativeApi_registerHostAddon(
            _env: *mut ::core::ffi::c_void,
            _class: *mut ::core::ffi::c_void,
        ) {
            __lingxia_register_host();
        }

        #[cfg(target_env = "ohos")]
        #[napi_derive_ohos::napi]
        pub fn lingxia_register_host_addon() {
            __lingxia_register_host();
        }

        #[cfg(target_os = "windows")]
        pub fn lingxia_register_host_addon() {
            __lingxia_register_host();
        }

        $crate::__host_cli!();
    };
}

/// The product's own command line, when the facade carries it.
#[cfg(feature = "product-cli")]
#[doc(hidden)]
#[macro_export]
macro_rules! __host_cli {
    () => {
        /// Answers as this product's command line if that is what this invocation is, and
        /// returns the exit code; `None` means carry on and be the app. Call it first in `main`.
        /// Windows only: on Apple the platform layer runs the command line with its data directory.
        #[cfg(target_os = "windows")]
        pub fn run_cli_if_invoked() -> Option<i32> {
            __lingxia_register_host();
            $crate::product_cli::run_if_invoked()
        }
    };
}

/// Without the product command line no invocation is one, so the app carries on.
#[cfg(not(feature = "product-cli"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __host_cli {
    () => {
        #[cfg(target_os = "windows")]
        pub fn run_cli_if_invoked() -> Option<i32> {
            None
        }
    };
}

fn snapshot_host_addons() -> Vec<Arc<dyn HostAddon>> {
    host_addons()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

#[cfg(feature = "product-cli")]
pub(crate) fn run_install_product_cli(cli: &mut crate::product_cli::ProductCli) {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.install_product_cli(cli);
    }
}

pub(crate) fn run_before_init() {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.before_init();
    }
}

pub(crate) fn run_configure_static_settings_targets(
    catalog: &mut crate::StaticSettingsTargetCatalog,
) {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.configure_static_settings_targets(catalog);
    }
}

pub(crate) fn run_install_native_settings_actions(
    registrar: &mut crate::NativeSettingsActionRegistrar,
) -> Result<(), String> {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.install_native_settings_actions(registrar)?;
    }
    Ok(())
}

pub(crate) fn run_install_navigation_routes(
    routes: &mut crate::navigation::NavigationRoutes,
) -> Result<(), String> {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.install_navigation_routes(routes)?;
    }
    Ok(())
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn run_install_terminal_links(links: &mut crate::terminal::Links) -> Result<(), String> {
    for addon in snapshot_host_addons() {
        addon.install_terminal_links(links)?;
    }
    Ok(())
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn run_install_terminal_hooks(hooks: &mut crate::terminal::Hooks) -> Result<(), String> {
    for addon in snapshot_host_addons() {
        addon.install_terminal_hooks(hooks)?;
    }
    Ok(())
}

pub(crate) fn run_install_logic_extensions() {
    #[cfg(any(feature = "standard", feature = "automation"))]
    {
        unsafe extern "Rust" {
            #[link_name = "lingxia_lxapp_run_host_extension_registration_v1"]
            fn run_host_extension_registration(action: Box<dyn FnOnce()>);
        }
        #[cfg(feature = "standard")]
        let installed = snapshot_host_addons();
        // SAFETY: this private ABI marks only synchronous native bootstrap
        // registration as control-capable. Calls through the public extension
        // API outside this phase remain StandardApp-only.
        unsafe {
            run_host_extension_registration(Box::new(move || {
                #[cfg(feature = "standard")]
                for addon in installed.iter() {
                    addon.install_logic_extensions();
                }
                #[cfg(feature = "automation")]
                lingxia_automation::register_automation_runtime();
            }))
        };
    }
}

/// Starts an lxapp's Logic with no page or window; only host addons get one, from
/// [`HostAddon::install_logic_launcher`].
#[derive(Clone)]
pub struct LogicLauncher {
    _sealed: (),
}

#[cfg(feature = "standard")]
impl LogicLauncher {
    /// Starts `appid`'s Logic (worker, then `App.onLaunch`) with no page, and returns once
    /// onLaunch settled, within `deadline`. The lease keeps that Logic alive; once the last
    /// lease drops, a session the user never opened ends 60 s later. Refuses the home app and
    /// host control sessions; never-opened sessions share a worker cap (`E_QUOTA`), and a
    /// user open that finds no free worker ends the oldest of them.
    pub async fn launch(
        &self,
        appid: &str,
        deadline: std::time::Duration,
    ) -> crate::Result<crate::host::LogicLease> {
        unsafe extern "Rust" {
            #[link_name = "lingxia_lxapp_launch_lxapp_logic_v1"]
            fn launch_lxapp_logic(
                appid: String,
                deadline: std::time::Duration,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = crate::Result<crate::host::LogicLease>> + Send,
                >,
            >;
        }
        // SAFETY: the symbol is lingxia-lxapp's, with this exact signature; this facade hands
        // it only to registered host addons.
        unsafe { launch_lxapp_logic(appid.to_string(), deadline) }.await
    }
}

/// Gives each registered addon its [`LogicLauncher`].
#[cfg(feature = "standard")]
pub(crate) fn run_install_logic_launchers() {
    for addon in snapshot_host_addons() {
        addon.install_logic_launcher(LogicLauncher { _sealed: () });
    }
}

pub(crate) fn run_install_host_apis() {
    let routes = HOST_ROUTES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    for install in routes {
        install();
    }
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.install_host_apis();
    }
}

pub(crate) fn resolve_app_resource_grants(
    _app: &Arc<LxApp>,
    authority: &mut NativeHostRuntimeAuthority<'_>,
) {
    for addon in snapshot_host_addons() {
        addon.issue_app_resource_grants(authority);
    }
}

#[cfg(feature = "devtool")]
pub(crate) fn resolve_devtools_resource_grants(
    _app: &Arc<LxApp>,
    authority: &mut NativeDevtoolsAuthority<'_>,
) {
    // Only a linked native devtools addon receives this authority. A dev
    // websocket/env signal alone never grants host automation.
    for addon in snapshot_host_addons() {
        addon.issue_devtools_app_resource_grants(authority);
    }
}

/// Whether any addon is installed — lets startup-path work skip entirely.
pub(crate) fn any_registered() -> bool {
    !snapshot_host_addons().is_empty()
}

/// First addon that names a campaign wins. The screen has one writer by
/// construction — a second opinion would just be a race for the same pixels.
pub(crate) fn run_select_campaign(launch: &crate::splash::Launch) -> crate::splash::CampaignChoice {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        let choice = addon.select_campaign(launch);
        if choice != crate::splash::CampaignChoice::default() {
            return choice;
        }
    }
    crate::splash::CampaignChoice::default()
}

pub(crate) fn run_after_init() {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.after_init();
    }
}

pub(crate) fn run_start_services() {
    let installed = snapshot_host_addons();
    for addon in installed.iter() {
        addon.start_services();
    }
}

#[cfg(all(test, feature = "product-cli"))]
mod tests {
    use super::{HostAddon, register_host_addon, run_install_product_cli};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static PRODUCT_CLI_INSTALLS: AtomicUsize = AtomicUsize::new(0);

    struct ProductCliAddon;

    impl HostAddon for ProductCliAddon {
        fn install_product_cli(&self, _cli: &mut crate::product_cli::ProductCli) {
            PRODUCT_CLI_INSTALLS.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn registered_addons_install_product_cli_before_runtime_startup() {
        let before = PRODUCT_CLI_INSTALLS.load(Ordering::SeqCst);
        register_host_addon(Box::new(ProductCliAddon));
        run_install_product_cli(&mut crate::product_cli::ProductCli::new());
        assert_eq!(PRODUCT_CLI_INSTALLS.load(Ordering::SeqCst), before + 1);
    }
}

#[cfg(test)]
mod host_tests {
    use super::{__register_host, Host, HostAddon};

    struct CountingHost {
        limit: u32,
    }

    impl HostAddon for CountingHost {}

    struct UnregisteredHost;

    impl HostAddon for UnregisteredHost {}

    #[test]
    fn a_route_reaches_the_registered_addon_by_its_type() {
        __register_host(CountingHost { limit: 7 }, || {});
        let host = Host::<CountingHost>::registered().expect("registered addon");
        assert_eq!(host.limit, 7);
        let missing = Host::<UnregisteredHost>::registered()
            .err()
            .expect("an addon no host! registered");
        assert_eq!(missing.code(), "E_NOT_FOUND");
    }
}
