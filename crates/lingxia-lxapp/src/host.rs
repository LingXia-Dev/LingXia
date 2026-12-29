//! Host API runtime and extension surface.
//!
//! Built-in host capabilities and third-party host extensions share the same
//! registry. External crates can define handlers and register them here.
use crate::lxapp::{AppSessionClass, LxApp, LxAppSessionStatus};

use futures::Stream;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use tokio::sync::{mpsc, oneshot};

#[macro_use]
mod macros;

mod device;
mod extension;
pub(crate) use extension::linked_versions;
mod lxapp_state;
pub(crate) use lxapp_state::LxAppStates;
#[cfg(feature = "testing")]
#[doc(hidden)]
pub mod testing;
#[cfg(feature = "js-appservice")]
pub use crate::appservice::{LogicCallError, LogicFunction};
#[cfg(feature = "js-appservice")]
pub use crate::lxapp::LogicLease;
pub use extension::{
    Ext, Extension, ExtensionContext, PlatformChannel, host_names_app, linked_extension_version,
    name_extension_apps, register_linked_extensions,
};
pub(crate) use extension::{release_extension_states, set_host_data_dir};
pub use lxapp_state::{FromLxApp, LxAppState};
/// The facade exports it as `lingxia::CancellationToken`, beside `LogicFunction`.
#[doc(hidden)]
#[cfg(feature = "js-appservice")]
pub use tokio_util::sync::CancellationToken;
pub mod page_state;
pub use page_state::{PageCallGuard, PageState, clear_page_state, track_page_call};
#[cfg(all(feature = "automation", feature = "webview"))]
mod embedded_document_probe;
#[cfg(all(feature = "automation", feature = "js-appservice"))]
mod native_mocks;
mod view_fetch;
#[cfg(all(feature = "automation", feature = "js-appservice"))]
pub use native_mocks::{NativeMockHook, register_native_mock_hook};
pub use view_fetch::{
    AppResetObserver, ViewFetchAnswer, ViewFetchFuture, ViewFetchHook, ViewFetchObservation,
    ViewFetchObserver, ViewFetchOrigin, ViewFetchResponse, ViewFetchResult, ViewFetchStep,
    register_app_reset_observer, register_view_fetch_hook, register_view_fetch_observer,
};
pub(crate) use view_fetch::{
    PendingViewFetch, next_view_fetch_id, notify_app_reset, view_fetch_hook, view_fetch_observer,
};
mod navigation;
pub(crate) use navigation::follow_link_without_logic;
mod navigator;

pub type JsonValue = serde_json::Value;

pub type HostCancel = oneshot::Receiver<()>;
pub type HostStream =
    Pin<Box<dyn Stream<Item = Result<HostStreamItem, lingxia_error::Error>> + Send + 'static>>;
pub type HostFuture<'a> =
    Pin<Box<dyn Future<Output = Result<HostOutput, lingxia_error::Error>> + Send + 'a>>;

pub enum HostStreamItem {
    Event(String),
    Return(String),
}

pub enum HostOutput {
    Json(String),
    Stream(HostStream),
}

#[doc(hidden)]
pub mod __native {
    use super::Future;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    // The macro calls these at the user's own types, so a missing trait names that type.
    #[diagnostic::on_unimplemented(
        message = "`{Self}` cannot be a `#[lingxia::native]` payload",
        label = "the payload must implement `serde::Deserialize`",
        note = "add `#[derive(serde::Deserialize)]` to it"
    )]
    pub trait NativePayload: DeserializeOwned {}
    impl<T: DeserializeOwned> NativePayload for T {}

    #[diagnostic::on_unimplemented(
        message = "`{Self}` cannot be returned from a `#[lingxia::native]` route",
        label = "the result must implement `serde::Serialize`",
        note = "add `#[derive(serde::Serialize)]` to it"
    )]
    pub trait NativeOutput: Serialize {}
    impl<T: Serialize> NativeOutput for T {}

    pub fn payload<T: NativePayload>(input: Option<&str>) -> lingxia_error::Result<T> {
        super::parse_input(input)
    }

    pub fn result<T: NativeOutput, E>(result: Result<T, E>) -> lingxia_error::Result<T>
    where
        lingxia_error::Error: From<E>,
    {
        result.map_err(Into::into)
    }

    /// An infallible route's return value.
    pub fn ok<T: NativeOutput>(value: T) -> lingxia_error::Result<T> {
        Ok(value)
    }

    /// A watch route's stream, or why it could not open.
    pub fn opened<S, E>(result: Result<S, E>) -> lingxia_error::Result<S>
    where
        lingxia_error::Error: From<E>,
    {
        result.map_err(Into::into)
    }

    pub fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        crate::executor::spawn(future)
    }

    /// Runs a plain-`fn` route on the blocking pool; a panic there fails the call as `E_INTERNAL`.
    pub async fn call_blocking<F, T>(f: F) -> lingxia_error::Result<T>
    where
        F: FnOnce() -> lingxia_error::Result<T> + Send + 'static,
        T: Send + 'static,
    {
        // Task-locals do not follow onto a blocking thread; carry the admitting document work.
        let work = crate::bridge::in_host_effect_work(f);
        match rong_rt::RongExecutor::global().spawn_blocking(work).await {
            Ok(result) => result,
            Err(err) if err.is_panic() => {
                let payload = err.into_panic();
                let message = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "non-string panic payload".to_string());
                Err(lingxia_error::Error::internal(format!(
                    "native route panicked: {message}"
                )))
            }
            Err(err) => Err(lingxia_error::Error::internal(err.to_string())),
        }
    }
}

/// Wire-level method kind generated for unary and stream handlers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostMethodKind {
    Call,
    Stream,
}

/// Route family stored in the effective inventory and Ready schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostRouteKind {
    Call,
    Stream,
    Channel,
}

/// The admission constraint attached to a host route.
///
/// This is deliberately a closed SDK enum. Dispatch policy determines
/// the caller set for each constraint; callers cannot select one from a bridge
/// payload or an app manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteAudience {
    /// Any lxapp session, of any class. Constrains the caller, not what the
    /// route may change.
    AppSessionOnly,
    /// The `ControlApp` session only.
    ControlAppOnly,
    /// Any host-bundled `ControlSurface` session (Terminal Settings, the browser
    /// system pages). Disjoint from `ControlAppOnly`.
    ControlSurfaceOnly,
    /// One specific host-bundled `ControlSurface` session identified by its app ID
    /// (for example `"app.lingxia.browser"` or `"app.lingxia.terminal-settings"`).
    ControlSurfaceApp(&'static str),
    /// The `ControlApp` session and every `ControlSurface` session.
    ControlAppOrSurface,
    /// The `ControlApp` session and one specific `ControlSurface` app ID.
    ControlAppOrSurfaceApp(&'static str),
}

impl RouteAudience {
    /// Whether this audience admits the `ControlApp` session.
    pub fn admits_control_app(self) -> bool {
        matches!(
            self,
            Self::AppSessionOnly
                | Self::ControlAppOnly
                | Self::ControlAppOrSurface
                | Self::ControlAppOrSurfaceApp(_)
        )
    }

    /// Whether this audience admits a `ControlSurface` session with `app_id`.
    pub fn admits_control_surface_app(self, app_id: &str) -> bool {
        match self {
            Self::AppSessionOnly | Self::ControlSurfaceOnly | Self::ControlAppOrSurface => true,
            Self::ControlSurfaceApp(owner) | Self::ControlAppOrSurfaceApp(owner) => owner == app_id,
            Self::ControlAppOnly => false,
        }
    }
}

/// A privileged native resource that may be assigned to one lxapp session.
///
/// The permission provider (or its default allow) is the request. The native
/// host seals the granted subset once that snapshot is ready, not from the
/// pending deny.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AppResourceGrant {
    Downloads,
    Automation,
    AutomationHost,
}

impl AppResourceGrant {
    pub const fn manifest_privilege(self) -> &'static str {
        match self {
            Self::Downloads => "downloads",
            Self::Automation => "automation",
            Self::AutomationHost => "host",
        }
    }
}

/// One-shot authority for assigning privileged resources to a newly created
/// app session. Only the lxapp session bootstrap constructs it.
pub struct NativeHostRuntimeAuthority<'a> {
    app_id: &'a str,
    session_id: u64,
    session_class: AppSessionClass,
    requested: HashSet<AppResourceGrant>,
    grants: &'a mut HashSet<AppResourceGrant>,
}

impl NativeHostRuntimeAuthority<'_> {
    pub fn app_id(&self) -> &str {
        self.app_id
    }

    pub const fn session_id(&self) -> u64 {
        self.session_id
    }

    pub const fn session_class(&self) -> AppSessionClass {
        self.session_class
    }

    pub fn requested(&self, grant: AppResourceGrant) -> bool {
        self.requested.contains(&grant)
    }

    pub fn grant(&mut self, grant: AppResourceGrant) -> bool {
        if !self.requested(grant) {
            return false;
        }
        self.grants.insert(grant);
        true
    }

    #[cfg(test)]
    pub(crate) fn for_test<'a>(
        app_id: &'a str,
        session_id: u64,
        session_class: AppSessionClass,
        requested: impl IntoIterator<Item = AppResourceGrant>,
        grants: &'a mut HashSet<AppResourceGrant>,
    ) -> NativeHostRuntimeAuthority<'a> {
        NativeHostRuntimeAuthority {
            app_id,
            session_id,
            session_class,
            requested: requested.into_iter().collect(),
            grants,
        }
    }
}

/// One-shot authority reserved for native devtools bootstrap. It cannot grant
/// Downloads access.
pub struct NativeDevtoolsAuthority<'a> {
    app_id: &'a str,
    session_id: u64,
    session_class: AppSessionClass,
    requested: HashSet<AppResourceGrant>,
    grants: &'a mut HashSet<AppResourceGrant>,
}

impl NativeDevtoolsAuthority<'_> {
    pub fn app_id(&self) -> &str {
        self.app_id
    }

    pub const fn session_id(&self) -> u64 {
        self.session_id
    }

    pub const fn session_class(&self) -> AppSessionClass {
        self.session_class
    }

    pub fn requested(&self, grant: AppResourceGrant) -> bool {
        self.requested.contains(&grant)
    }

    pub fn grant(&mut self, grant: AppResourceGrant) -> bool {
        if !matches!(
            grant,
            AppResourceGrant::Automation | AppResourceGrant::AutomationHost
        ) || !self.requested(grant)
        {
            return false;
        }
        self.grants.insert(grant);
        true
    }

    pub fn grant_automation(&mut self) -> bool {
        let automation = self.grant(AppResourceGrant::Automation);
        let host = self.grant(AppResourceGrant::AutomationHost);
        automation | host
    }

    #[cfg(test)]
    pub(crate) fn for_test<'a>(
        app_id: &'a str,
        session_id: u64,
        session_class: AppSessionClass,
        requested: impl IntoIterator<Item = AppResourceGrant>,
        grants: &'a mut HashSet<AppResourceGrant>,
    ) -> NativeDevtoolsAuthority<'a> {
        NativeDevtoolsAuthority {
            app_id,
            session_id,
            session_class,
            requested: requested.into_iter().collect(),
            grants,
        }
    }
}

pub(crate) type AppResourceGrantResolver =
    dyn for<'a> Fn(&Arc<LxApp>, &mut NativeHostRuntimeAuthority<'a>) + Send + Sync + 'static;
pub(crate) type DevtoolsResourceGrantResolver =
    dyn for<'a> Fn(&Arc<LxApp>, &mut NativeDevtoolsAuthority<'a>) + Send + Sync + 'static;

static APP_RESOURCE_GRANT_RESOLVER: OnceLock<Arc<AppResourceGrantResolver>> = OnceLock::new();
static DEVTOOLS_RESOURCE_GRANT_RESOLVER: OnceLock<Arc<DevtoolsResourceGrantResolver>> =
    OnceLock::new();

/// Seal the native host's per-session grant resolvers during the lxapp
/// bootstrap transaction. There is deliberately no downstream installer:
/// extensions can contribute through `HostAddon`, but cannot win a race for
/// these process-wide slots.
pub(crate) fn install_bootstrap_resource_grant_resolvers(
    app: Option<Arc<AppResourceGrantResolver>>,
    devtools: Option<Arc<DevtoolsResourceGrantResolver>>,
) -> Result<(), &'static str> {
    if APP_RESOURCE_GRANT_RESOLVER.get().is_some()
        || (devtools.is_some() && DEVTOOLS_RESOURCE_GRANT_RESOLVER.get().is_some())
    {
        return Err("native resource grant resolvers were already installed");
    }
    if let Some(resolver) = app {
        APP_RESOURCE_GRANT_RESOLVER
            .set(resolver)
            .map_err(|_| "native app resource grant resolver was already installed")?;
    }
    if let Some(resolver) = devtools {
        DEVTOOLS_RESOURCE_GRANT_RESOLVER
            .set(resolver)
            .map_err(|_| "native devtools grant resolver was already installed")?;
    }
    Ok(())
}

pub(crate) fn seal_app_resource_grants(app: &Arc<LxApp>) {
    if !app.permissions_ready() {
        // Pending is deny. Sealing that into the OnceLock would stick even
        // after the registry answers.
        return;
    }
    if !app.claim_resource_grant_seal() {
        return;
    }
    let requested: HashSet<_> = [
        AppResourceGrant::Downloads,
        AppResourceGrant::Automation,
        AppResourceGrant::AutomationHost,
    ]
    .into_iter()
    .filter(|grant| {
        let privilege = crate::LxAppSecurityPrivilege::new(grant.manifest_privilege())
            .expect("resource grants use valid manifest privilege ids");
        app.has_security_privilege(&privilege)
    })
    .collect();
    let mut grants = HashSet::new();
    if let Some(resolver) = APP_RESOURCE_GRANT_RESOLVER.get() {
        let mut authority = NativeHostRuntimeAuthority {
            app_id: &app.appid,
            session_id: app.session_id(),
            session_class: app.app_session_class(),
            requested: requested.clone(),
            grants: &mut grants,
        };
        resolver(app, &mut authority);
    }
    if let Some(resolver) = DEVTOOLS_RESOURCE_GRANT_RESOLVER.get() {
        let mut authority = NativeDevtoolsAuthority {
            app_id: &app.appid,
            session_id: app.session_id(),
            session_class: app.app_session_class(),
            requested,
            grants: &mut grants,
        };
        resolver(app, &mut authority);
    }
    app.seal_resource_grants(grants);
}

/// Native identity of one authenticated lxapp session.
///
/// The constructor is crate-private: an app id in a bridge payload or manifest
/// cannot create or replace this identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppIdentity {
    app_id: Arc<str>,
    session_id: u64,
}

impl AppIdentity {
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub const fn session_id(&self) -> u64 {
        self.session_id
    }
}

/// Filesystem namespace assigned to an lxapp by the native runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppStorageNamespace {
    storage_file: PathBuf,
    user_data: PathBuf,
    user_cache: PathBuf,
    temporary: PathBuf,
}

impl AppStorageNamespace {
    pub fn storage_file(&self) -> &Path {
        &self.storage_file
    }

    pub fn user_data(&self) -> &Path {
        &self.user_data
    }

    pub fn user_cache(&self) -> &Path {
        &self.user_cache
    }

    pub fn temporary(&self) -> &Path {
        &self.temporary
    }
}

/// Native-issued resource grants attached to one live lxapp session.
///
/// Transient paths and references are issued by native pickers and keyed by
/// the immutable app/session identity. A retained scope fails closed once the
/// native app session is gone.
#[derive(Clone)]
pub struct AppResourceGrants {
    app_id: Arc<str>,
    session_id: u64,
    owner: Weak<LxApp>,
}

impl fmt::Debug for AppResourceGrants {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppResourceGrants")
            .field("app_id", &self.app_id)
            .field("session_id", &self.session_id)
            .finish_non_exhaustive()
    }
}

impl AppResourceGrants {
    fn live_owner(&self) -> Result<Arc<LxApp>, lingxia_error::Error> {
        let app = self.owner.upgrade().ok_or_else(|| {
            lingxia_error::Error::not_found("lxapp resource scope is no longer live")
        })?;
        if app.appid != self.app_id.as_ref()
            || app.session_id() != self.session_id
            || matches!(
                app.status(),
                LxAppSessionStatus::Closed
                    | LxAppSessionStatus::Closing
                    | LxAppSessionStatus::Restarting
            ) && !app.serves_native_plugin_page_unopened()
        {
            return Err(lingxia_error::Error::not_found(
                "lxapp resource scope no longer matches its native session",
            ));
        }
        Ok(app)
    }

    /// Resolve a native-issued transient `lx://temp/...` grant.
    pub fn resolve_transient_file(&self, resource: &str) -> Result<PathBuf, lingxia_error::Error> {
        if !resource.trim().starts_with("lx://temp/") {
            return Err(lingxia_error::Error::invalid_arg(
                "expected a native-issued lx://temp resource grant",
            ));
        }
        self.live_owner()?.resolve_accessible_path(resource)
    }

    /// Test a native-issued opaque file reference for this exact app session.
    pub fn contains_file_reference(&self, reference: &str) -> bool {
        self.live_owner()
            .is_ok_and(|app| app.has_transient_file_reference(reference))
    }

    /// Whether the native host assigned this privileged resource to this live
    /// session. A manifest declaration alone never makes this return true.
    pub fn contains(&self, grant: AppResourceGrant) -> bool {
        self.live_owner()
            .is_ok_and(|app| app.has_resource_grant(grant))
    }
}

/// Native-derived resource scope of an authenticated lxapp session.
///
/// This value is constructed from the owning [`LxApp`], never from bridge
/// payload fields. Route audience admission and resource authorization remain
/// distinct: handlers use this scope after admission to resolve app-owned
/// storage or native-issued resource grants.
#[derive(Debug, Clone)]
pub struct AppScope {
    identity: AppIdentity,
    storage: AppStorageNamespace,
    resource_grants: AppResourceGrants,
}

impl AppScope {
    pub(crate) fn from_lxapp(app: &Arc<LxApp>) -> Self {
        let app_id: Arc<str> = Arc::from(app.appid.as_str());
        let session_id = app.session_id();
        Self {
            identity: AppIdentity {
                app_id: Arc::clone(&app_id),
                session_id,
            },
            storage: AppStorageNamespace {
                storage_file: app.storage_file_path.clone(),
                user_data: app.user_data_dir.clone(),
                user_cache: app.user_cache_dir.clone(),
                temporary: app.temp_dir.clone(),
            },
            resource_grants: AppResourceGrants {
                app_id,
                session_id,
                owner: Arc::downgrade(app),
            },
        }
    }

    pub fn identity(&self) -> &AppIdentity {
        &self.identity
    }

    pub fn storage(&self) -> &AppStorageNamespace {
        &self.storage
    }

    pub fn resource_grants(&self) -> &AppResourceGrants {
        &self.resource_grants
    }

    /// Resolve a path only within this app's native storage namespace or its
    /// native-issued transient grants.
    pub fn resolve_accessible_path(&self, resource: &str) -> Result<PathBuf, lingxia_error::Error> {
        self.resource_grants
            .live_owner()?
            .resolve_accessible_path(resource)
    }

    fn belongs_to(&self, app: &Arc<LxApp>) -> bool {
        self.identity.app_id() == app.appid
            && self.identity.session_id() == app.session_id()
            && self.resource_grants.owner.ptr_eq(&Arc::downgrade(app))
    }

    #[cfg(any(test, feature = "test-utils"))]
    fn for_test(app_id: &str, session_id: u64) -> Self {
        let app_id: Arc<str> = Arc::from(app_id);
        Self {
            identity: AppIdentity {
                app_id: Arc::clone(&app_id),
                session_id,
            },
            storage: AppStorageNamespace {
                storage_file: PathBuf::new(),
                user_data: PathBuf::new(),
                user_cache: PathBuf::new(),
                temporary: PathBuf::new(),
            },
            resource_grants: AppResourceGrants {
                app_id,
                session_id,
                owner: Weak::new(),
            },
        }
    }
}

/// Authenticated source for a native route invocation: the native lxapp
/// session that owns the calling bridge, never a value from the payload.
#[derive(Clone)]
pub struct AuthenticatedCaller {
    source: AuthenticatedCallerSource,
}

#[derive(Clone)]
enum AuthenticatedCallerSource {
    LxAppSession {
        class: AppSessionClass,
        scope: AppScope,
    },
}

impl AuthenticatedCaller {
    pub(crate) fn for_lxapp(app: &Arc<LxApp>) -> Self {
        Self {
            source: AuthenticatedCallerSource::LxAppSession {
                class: app.app_session_class(),
                scope: AppScope::from_lxapp(app),
            },
        }
    }

    pub fn app_scope(&self) -> &AppScope {
        match &self.source {
            AuthenticatedCallerSource::LxAppSession { scope, .. } => scope,
        }
    }

    /// Whether the caller's live session holds registry privilege class `id` as `access` reads
    /// it; a closed one holds none.
    pub fn has_security_privilege(&self, id: &str, access: ExtensionAccess) -> bool {
        let Ok(app) = self.app_scope().resource_grants().live_owner() else {
            return false;
        };
        crate::LxAppSecurityPrivilege::new(id).is_ok_and(|privilege| match access {
            ExtensionAccess::Default => app.has_security_privilege(&privilege),
            ExtensionAccess::Granted => app.is_granted_security_privilege(&privilege),
            ExtensionAccess::Host => {
                app.permissions_ready() && extension::host_names_app(id, &app.appid)
            }
        })
    }

    /// Whether the caller's live session declares extension `id` in its `nativeExtensions`; a
    /// closed one declares none.
    pub fn declares_extension(&self, id: &str) -> bool {
        self.app_scope()
            .resource_grants()
            .live_owner()
            .is_ok_and(|app| app.declares_extension(id))
    }

    /// The native-assigned class of the caller's session. For routes that
    /// admit every session and then scope what each class may touch; it is
    /// not an authorization check.
    pub fn session_class(&self) -> AppSessionClass {
        match &self.source {
            AuthenticatedCallerSource::LxAppSession { class, .. } => *class,
        }
    }

    #[cfg(test)]
    pub(crate) fn standard_for_test(session_id: u64) -> Self {
        Self {
            source: AuthenticatedCallerSource::LxAppSession {
                class: AppSessionClass::StandardApp,
                scope: AppScope::for_test("test.standard", session_id),
            },
        }
    }

    #[cfg(test)]
    pub(crate) fn control_for_test(session_id: u64) -> Self {
        Self {
            source: AuthenticatedCallerSource::LxAppSession {
                class: AppSessionClass::ControlApp,
                scope: AppScope::for_test("test.control", session_id),
            },
        }
    }

    #[cfg(test)]
    pub(crate) fn surface_for_test(session_id: u64) -> Self {
        Self {
            source: AuthenticatedCallerSource::LxAppSession {
                class: AppSessionClass::ControlSurface,
                scope: AppScope::for_test("test.surface", session_id),
            },
        }
    }

    #[cfg(feature = "test-utils")]
    pub(crate) fn lxapp_session_for_test(
        app_id: &str,
        session_id: u64,
        class: AppSessionClass,
    ) -> Self {
        Self {
            source: AuthenticatedCallerSource::LxAppSession {
                class,
                scope: AppScope::for_test(app_id, session_id),
            },
        }
    }
}

/// Authenticated, native-created context passed to every host handler.
///
/// Its constructor is private to bridge dispatch. Third-party handlers may
/// inspect or clone it, but cannot mint a different caller or app scope.
#[derive(Clone)]
pub struct HostInvocationContext {
    caller: AuthenticatedCaller,
    lxapp: Arc<LxApp>,
    /// The page whose View or `page.native` issued the call, as it was when the call arrived. It
    /// does not keep the page alive.
    page: Option<CallingPage>,
    /// The native extension whose route is called, from the route's registration.
    extension: Option<&'static str>,
    /// The function a Logic caller passed after its input.
    #[cfg(feature = "js-appservice")]
    logic_function: Option<crate::appservice::LogicFunction>,
}

#[derive(Clone)]
struct CallingPage {
    id: crate::page::PageInstanceId,
    visit: crate::page::PageVisit,
}

impl CallingPage {
    fn of(page: &crate::page::PageInstance) -> Self {
        Self {
            id: page.instance_id(),
            visit: page.visit(),
        }
    }
}

impl HostInvocationContext {
    /// Derive an invocation context from a live Logic worker context.
    ///
    #[doc(hidden)]
    #[cfg(feature = "js-appservice")]
    pub fn for_logic_context(ctx: &rong::JSContext) -> rong::JSResult<Self> {
        Self::for_logic_context_with_page(ctx, None)
    }

    /// Derive an invocation context from a live Logic worker context, optionally bound to
    /// a page instance (`page.native`).
    #[doc(hidden)]
    #[cfg(feature = "js-appservice")]
    pub fn for_logic_context_with_page(
        ctx: &rong::JSContext,
        page_id: Option<String>,
    ) -> rong::JSResult<Self> {
        let lxapp = LxApp::from_ctx(ctx)?;
        let page = match page_id {
            Some(id) if !id.is_empty() => {
                crate::page::PageInstanceId::parse(id).and_then(|parsed| {
                    lxapp
                        .get_page_by_instance_id(&parsed)
                        .map(|page| CallingPage::of(&page))
                })
            }
            _ => None,
        };
        Ok(Self {
            caller: AuthenticatedCaller::for_lxapp(&lxapp),
            lxapp,
            page,
            extension: None,
            logic_function: None,
        })
    }

    /// Carries `function`, which the calling Logic passed after its input, to the route as
    /// its `LogicFunction` argument. The function stays in `ctx`, the caller's own context.
    #[doc(hidden)]
    #[cfg(feature = "js-appservice")]
    pub fn with_logic_function(
        mut self,
        ctx: &rong::JSContext,
        function: rong::JSFunc,
    ) -> rong::JSResult<Self> {
        if !LxApp::from_ctx(ctx).is_ok_and(|app| Arc::ptr_eq(&app, &self.lxapp)) {
            return Err(rong::HostError::new(
                rong::error::E_INVALID_STATE,
                "a function is passed only by the Logic making the call",
            )
            .into());
        }
        self.logic_function = Some(crate::appservice::LogicFunction::hold(ctx, function)?);
        Ok(self)
    }

    #[cfg(feature = "js-appservice")]
    pub(crate) fn logic_function(&self) -> Option<crate::appservice::LogicFunction> {
        self.logic_function.clone()
    }

    pub(crate) fn for_dispatch(
        lxapp: Arc<LxApp>,
        caller: &AuthenticatedCaller,
        page: Option<&crate::page::PageInstance>,
    ) -> Option<Self> {
        if let AuthenticatedCallerSource::LxAppSession { scope, .. } = &caller.source
            && !scope.belongs_to(&lxapp)
        {
            return None;
        }
        Some(Self {
            caller: caller.clone(),
            lxapp,
            page: page.map(CallingPage::of),
            extension: None,
            #[cfg(feature = "js-appservice")]
            logic_function: None,
        })
    }

    pub fn caller(&self) -> &AuthenticatedCaller {
        &self.caller
    }

    pub fn app_scope(&self) -> &AppScope {
        self.caller.app_scope()
    }

    pub fn lxapp(&self) -> Arc<LxApp> {
        Arc::clone(&self.lxapp)
    }

    /// The page whose View or `page.native` made this call; `None` when no page did (module-level
    /// `native`). A route takes it as a [`PageVisit`](crate::PageVisit) parameter.
    pub(crate) fn page(&self) -> Option<crate::page::PageVisit> {
        self.page.as_ref().map(|page| page.visit.clone())
    }

    /// [`Self::page`], for the runtime's own routes.
    pub(crate) fn page_instance(&self) -> Option<crate::page::PageInstance> {
        self.lxapp.get_page_by_instance_id(&self.page.as_ref()?.id)
    }

    /// The native extension whose route this call reached, if any.
    pub fn extension(&self) -> Option<&'static str> {
        self.extension
    }

    /// The page instance id attached to this call, if any (`None` for module-level `native`).
    pub fn page_id(&self) -> Option<&str> {
        self.page.as_ref().map(|page| page.id.as_str())
    }
}

/// The sole route authorization point: the route's audience admits the caller's class, and a
/// native extension's route also needs the caller to declare the extension in its manifest and
/// to hold the registry privilege class named by its id.
pub fn authorize(caller: &AuthenticatedCaller, policy: EffectiveRoutePolicy) -> bool {
    admits_audience(caller, policy.audience())
        && policy.extension().is_none_or(|id| {
            caller.declares_extension(id)
                && caller.has_security_privilege(id, policy.extension_access)
        })
}

/// [`authorize`] for a call: an extension refusal is logged once per app, extension and
/// reason, since the caller only sees the route as missing.
fn authorize_call(name: &str, caller: &AuthenticatedCaller, policy: EffectiveRoutePolicy) -> bool {
    if authorize(caller, policy) {
        return true;
    }
    if let Some((id, refusal)) = extension_refusal(caller, policy) {
        type Reported = HashSet<(String, &'static str, ExtensionRefusal)>;
        static REPORTED: Mutex<Option<Reported>> = Mutex::new(None);
        let app_id = caller.app_scope().identity().app_id().to_string();
        let mut reported = REPORTED.lock().unwrap_or_else(|poison| poison.into_inner());
        if reported
            .get_or_insert_default()
            .insert((app_id.clone(), id, refusal))
        {
            let why = match refusal {
                ExtensionRefusal::Undeclared => {
                    format!("without declaring it; add \"{id}\" to lxapp.json nativeExtensions")
                }
                ExtensionRefusal::Unprivileged(ExtensionAccess::Default) => {
                    format!("but its registry grant leaves out privilege class \"{id}\"")
                }
                ExtensionRefusal::Unprivileged(ExtensionAccess::Granted) => {
                    format!("which is granted only: its registry grant must name \"{id}\"")
                }
                ExtensionRefusal::Unprivileged(ExtensionAccess::Host) => {
                    format!(
                        "which only the lxapps this host names may call; name it under \"{id}\" in \
                         [package.metadata.lingxia.extension-apps] of the host's Cargo.toml"
                    )
                }
            };
            crate::warn!("{app_id} called {name} of native extension {id} {why}");
        }
    }
    false
}

/// Why a caller whose class the audience admits, in an open session with its registry grant
/// decided, was refused an extension route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ExtensionRefusal {
    Undeclared,
    Unprivileged(ExtensionAccess),
}

/// The refusal worth telling the developer about; `None` when [`authorize`] would admit the
/// call or refused it for the audience, a closed session or a pending grant.
fn extension_refusal(
    caller: &AuthenticatedCaller,
    policy: EffectiveRoutePolicy,
) -> Option<(&'static str, ExtensionRefusal)> {
    let id = policy.extension()?;
    if !admits_audience(caller, policy.audience()) {
        return None;
    }
    let app = caller.app_scope().resource_grants().live_owner().ok()?;
    if !app.permissions_ready() {
        return None;
    }
    if !caller.declares_extension(id) {
        Some((id, ExtensionRefusal::Undeclared))
    } else if !caller.has_security_privilege(id, policy.extension_access) {
        Some((id, ExtensionRefusal::Unprivileged(policy.extension_access)))
    } else {
        None
    }
}

fn admits_audience(caller: &AuthenticatedCaller, audience: RouteAudience) -> bool {
    let class = caller.session_class();
    let app_id = caller.app_scope().identity().app_id();
    match audience {
        RouteAudience::AppSessionOnly => true,
        RouteAudience::ControlAppOnly => class == AppSessionClass::ControlApp,
        RouteAudience::ControlSurfaceOnly => class == AppSessionClass::ControlSurface,
        RouteAudience::ControlSurfaceApp(owner) => {
            class == AppSessionClass::ControlSurface && app_id == owner
        }
        RouteAudience::ControlAppOrSurface => matches!(
            class,
            AppSessionClass::ControlApp | AppSessionClass::ControlSurface
        ),
        RouteAudience::ControlAppOrSurfaceApp(owner) => {
            class == AppSessionClass::ControlApp
                || (class == AppSessionClass::ControlSurface && app_id == owner)
        }
    }
}

/// The admission policy resolved when a route is registered.
///
/// Policy evaluation is intentionally separate from registration so every
/// route family can carry the same immutable metadata before dispatch starts
/// using it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EffectiveRoutePolicy {
    audience: RouteAudience,
    /// The native extension that registered the route.
    extension: Option<&'static str>,
    extension_access: ExtensionAccess,
}

/// Which lxapps hold a native extension's privilege class, from its
/// `[package.metadata.lingxia.extension] access`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ExtensionAccess {
    /// The registry privilege model: allowed unless the app's registry grant leaves it out.
    #[default]
    Default,
    /// Only home, and an app whose registry grant's allowlist names the id (or `*`); no
    /// registry, no record and an unconstrained grant are all refused.
    Granted,
    /// Only the lxapps the host's `Cargo.toml` names for the extension: neither being home nor
    /// a registry grant is enough.
    Host,
}

/// Read-only metadata for one production route.
///
/// Handlers are deliberately absent: callers can inspect the effective
/// registration without gaining an invocation capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EffectiveRouteMetadata {
    kind: HostRouteKind,
    policy: EffectiveRoutePolicy,
}

impl EffectiveRouteMetadata {
    pub const fn kind(self) -> HostRouteKind {
        self.kind
    }

    pub const fn policy(self) -> EffectiveRoutePolicy {
        self.policy
    }

    pub const fn audience(self) -> RouteAudience {
        self.policy.audience()
    }
}

impl EffectiveRoutePolicy {
    pub const fn new(audience: RouteAudience) -> Self {
        Self {
            audience,
            extension: None,
            extension_access: ExtensionAccess::Default,
        }
    }

    pub const fn audience(self) -> RouteAudience {
        self.audience
    }

    /// The id of the native extension that registered the route, which is also the registry
    /// privilege class a caller needs.
    pub const fn extension(self) -> Option<&'static str> {
        self.extension
    }

    /// Which callers hold the extension's privilege class.
    pub const fn extension_access(self) -> ExtensionAccess {
        self.extension_access
    }

    const fn in_extension(self, id: &'static str, access: ExtensionAccess) -> Self {
        Self {
            extension: Some(id),
            extension_access: access,
            ..self
        }
    }
}

pub struct HostRegistration {
    namespace: &'static str,
    method: &'static str,
    handler: Arc<dyn HostHandler>,
    kind: HostMethodKind,
    policy: EffectiveRoutePolicy,
}

impl HostRegistration {
    pub fn new(
        namespace: &'static str,
        method: &'static str,
        audience: RouteAudience,
        handler: Arc<dyn HostHandler>,
    ) -> Self {
        Self {
            namespace,
            method,
            handler,
            kind: HostMethodKind::Call,
            policy: EffectiveRoutePolicy::new(audience),
        }
    }

    pub fn stream(
        namespace: &'static str,
        method: &'static str,
        audience: RouteAudience,
        handler: Arc<dyn HostHandler>,
    ) -> Self {
        Self {
            namespace,
            method,
            handler,
            kind: HostMethodKind::Stream,
            policy: EffectiveRoutePolicy::new(audience),
        }
    }

    pub const fn policy(&self) -> EffectiveRoutePolicy {
        self.policy
    }

    pub const fn audience(&self) -> RouteAudience {
        self.policy.audience()
    }
}

/// Host API handler trait - for view layer to call host app capabilities.
///
/// Design constraints:
/// - `input` is owned to avoid capturing borrows in `'static` futures.
/// - `cancel` is reachable so handlers can stop work early.
/// - `call` only constructs a lazy future; it must not perform a side effect
///   before that future is first polled. Bridge admission commits that poll
///   against document revocation and may cancel it before polling begins.
pub trait HostHandler: Send + Sync + 'static {
    fn call<'a>(
        &'a self,
        invocation: HostInvocationContext,
        input: Option<String>,
        cancel: HostCancel,
    ) -> HostFuture<'a>;
}

/// Synchronous host route handler (`#[lingxia::native("ns.method", sync)]`).
/// Runs directly on the Logic JS thread: must be short, non-blocking, and I/O-free.
pub trait SyncHostHandler: Send + Sync + 'static {
    fn call_sync(
        &self,
        invocation: HostInvocationContext,
        input: Option<String>,
    ) -> lingxia_error::Result<HostOutput>;
}

struct SyncAsAsyncHostHandler(Arc<dyn SyncHostHandler>);

impl HostHandler for SyncAsAsyncHostHandler {
    fn call<'a>(
        &'a self,
        invocation: HostInvocationContext,
        input: Option<String>,
        _cancel: HostCancel,
    ) -> HostFuture<'a> {
        let handler = Arc::clone(&self.0);
        Box::pin(async move { handler.call_sync(invocation, input) })
    }
}

/// Registration record for a synchronous native route.
pub struct SyncHostRegistration {
    namespace: &'static str,
    method: &'static str,
    handler: Arc<dyn SyncHostHandler>,
    policy: EffectiveRoutePolicy,
}

impl SyncHostRegistration {
    pub fn new(
        namespace: &'static str,
        method: &'static str,
        audience: RouteAudience,
        handler: Arc<dyn SyncHostHandler>,
    ) -> Self {
        Self {
            namespace,
            method,
            handler,
            policy: EffectiveRoutePolicy::new(audience),
        }
    }

    pub const fn policy(&self) -> EffectiveRoutePolicy {
        self.policy
    }
}

enum RouteHandler {
    Host(Arc<dyn HostHandler>),
    SyncHost(Arc<dyn SyncHostHandler>),
    Channel(Arc<dyn ChannelHandler>),
}

/// An extension route's handler: its invocations name the extension, for `Ext<T>`.
struct InExtension<H: ?Sized> {
    id: &'static str,
    inner: Arc<H>,
}

impl HostHandler for InExtension<dyn HostHandler> {
    fn call<'a>(
        &'a self,
        mut invocation: HostInvocationContext,
        input: Option<String>,
        cancel: HostCancel,
    ) -> HostFuture<'a> {
        invocation.extension = Some(self.id);
        self.inner.call(invocation, input, cancel)
    }
}

impl SyncHostHandler for InExtension<dyn SyncHostHandler> {
    fn call_sync(
        &self,
        mut invocation: HostInvocationContext,
        input: Option<String>,
    ) -> lingxia_error::Result<HostOutput> {
        invocation.extension = Some(self.id);
        self.inner.call_sync(invocation, input)
    }
}

impl ChannelHandler for InExtension<dyn ChannelHandler> {
    fn on_open(
        &self,
        mut invocation: HostInvocationContext,
        ctx: ChannelContext,
        params: Option<String>,
    ) {
        invocation.extension = Some(self.id);
        self.inner.on_open(invocation, ctx, params)
    }
}

impl RouteHandler {
    fn for_policy(self, policy: EffectiveRoutePolicy) -> Self {
        let Some(id) = policy.extension() else {
            return self;
        };
        match self {
            Self::Host(inner) => Self::Host(Arc::new(InExtension { id, inner })),
            Self::SyncHost(inner) => Self::SyncHost(Arc::new(InExtension { id, inner })),
            Self::Channel(inner) => Self::Channel(Arc::new(InExtension { id, inner })),
        }
    }
}

/// One fully resolved production route. There is no constructor for a handler
/// without its immutable effective metadata.
struct EffectiveRouteRecord {
    metadata: EffectiveRouteMetadata,
    handler: RouteHandler,
}

/// Shared inventory for unary, stream, notification, and channel dispatch.
struct EffectiveRouteRegistry {
    routes: HashMap<String, EffectiveRouteRecord>,
}

impl EffectiveRouteRegistry {
    fn new() -> Self {
        Self {
            routes: HashMap::new(),
        }
    }

    fn try_register(&mut self, key: String, route: EffectiveRouteRecord) -> bool {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.routes.entry(key) {
            entry.insert(route);
            true
        } else {
            false
        }
    }

    fn inventory_for_caller(
        &self,
        caller: &AuthenticatedCaller,
    ) -> HashMap<String, EffectiveRouteMetadata> {
        self.routes
            .iter()
            .filter(|(_, route)| authorize(caller, route.metadata.policy()))
            .map(|(key, route)| (key.clone(), route.metadata))
            .collect()
    }

    fn schema_for_caller(&self, caller: &AuthenticatedCaller) -> HostRouteSchema {
        HostRouteSchema::from_inventory(self.inventory_for_caller(caller))
    }

    fn host_for_caller(
        &self,
        name: &str,
        caller: &AuthenticatedCaller,
    ) -> Option<Arc<dyn HostHandler>> {
        let route = self.routes.get(name)?;
        if !authorize_call(name, caller, route.metadata.policy()) {
            return None;
        }
        match &route.handler {
            RouteHandler::Host(handler) => Some(Arc::clone(handler)),
            RouteHandler::SyncHost(handler) => {
                Some(Arc::new(SyncAsAsyncHostHandler(Arc::clone(handler))))
            }
            RouteHandler::Channel(_) => None,
        }
    }

    fn sync_host_for_caller(
        &self,
        name: &str,
        caller: &AuthenticatedCaller,
    ) -> Option<Arc<dyn SyncHostHandler>> {
        let route = self.routes.get(name)?;
        if !authorize_call(name, caller, route.metadata.policy()) {
            return None;
        }
        match &route.handler {
            RouteHandler::SyncHost(handler) => Some(Arc::clone(handler)),
            RouteHandler::Host(_) | RouteHandler::Channel(_) => None,
        }
    }

    fn channel_for_caller(
        &self,
        name: &str,
        caller: &AuthenticatedCaller,
    ) -> Option<Arc<dyn ChannelHandler>> {
        let route = self.routes.get(name)?;
        if !authorize_call(name, caller, route.metadata.policy()) {
            return None;
        }
        match &route.handler {
            RouteHandler::Channel(handler) => Some(Arc::clone(handler)),
            RouteHandler::Host(_) | RouteHandler::SyncHost(_) => None,
        }
    }
}

/// Global effective route inventory and handler registry.
static GLOBAL_ROUTE_REGISTRY: OnceLock<Mutex<EffectiveRouteRegistry>> = OnceLock::new();

fn get_route_registry() -> &'static Mutex<EffectiveRouteRegistry> {
    GLOBAL_ROUTE_REGISTRY.get_or_init(|| Mutex::new(EffectiveRouteRegistry::new()))
}

fn validate_host_namespace(namespace: &str) {
    assert_ne!(
        namespace, "channel",
        "host namespace 'channel' is reserved by the JS API; choose a different namespace"
    );
}

fn register_effective_route(key: String, mut route: EffectiveRouteRecord) {
    route.handler = route.handler.for_policy(route.metadata.policy);
    let inserted = {
        let mut registry = get_route_registry().lock().unwrap();
        registry.try_register(key.clone(), route)
    };
    assert!(
        inserted,
        "duplicate effective route registration for host.{key}"
    );
}

pub fn register_host_route(
    namespace: &str,
    method: &str,
    audience: RouteAudience,
    handler: Arc<dyn HostHandler>,
) {
    validate_host_namespace(namespace);
    let key = format!("{namespace}.{method}");
    register_effective_route(
        key,
        EffectiveRouteRecord {
            metadata: EffectiveRouteMetadata {
                kind: HostRouteKind::Call,
                policy: EffectiveRoutePolicy::new(audience),
            },
            handler: RouteHandler::Host(handler),
        },
    );
}

pub fn register_host(registration: HostRegistration) {
    validate_host_namespace(registration.namespace);
    let key = format!("{}.{}", registration.namespace, registration.method);
    register_effective_route(
        key,
        EffectiveRouteRecord {
            metadata: EffectiveRouteMetadata {
                kind: match registration.kind {
                    HostMethodKind::Call => HostRouteKind::Call,
                    HostMethodKind::Stream => HostRouteKind::Stream,
                },
                policy: registration.policy,
            },
            handler: RouteHandler::Host(registration.handler),
        },
    );
}

/// Unified registration entry returned by the `#[native]` macro for all modes
/// (unary, stream, channel). Runtime assembly seals every entry into the shared
/// effective route inventory.
pub enum HostRegistrationEntry {
    Handler(HostRegistration),
    SyncHandler(SyncHostRegistration),
    Channel(ChannelRegistration),
}

impl HostRegistrationEntry {
    pub const fn policy(&self) -> EffectiveRoutePolicy {
        match self {
            Self::Handler(registration) => registration.policy(),
            Self::SyncHandler(registration) => registration.policy(),
            Self::Channel(registration) => registration.policy(),
        }
    }

    pub const fn audience(&self) -> RouteAudience {
        self.policy().audience()
    }

    /// Tags the route as native extension `id`'s, so `authorize` requires that privilege class
    /// as `access` reads it.
    #[doc(hidden)]
    pub fn in_extension(mut self, id: &'static str, access: ExtensionAccess) -> Self {
        let policy = match &mut self {
            Self::Handler(registration) => &mut registration.policy,
            Self::SyncHandler(registration) => &mut registration.policy,
            Self::Channel(registration) => &mut registration.policy,
        };
        *policy = policy.in_extension(id, access);
        self
    }
}

pub fn register_sync_host(registration: SyncHostRegistration) {
    validate_host_namespace(registration.namespace);
    let key = format!("{}.{}", registration.namespace, registration.method);
    register_effective_route(
        key,
        EffectiveRouteRecord {
            metadata: EffectiveRouteMetadata {
                kind: HostRouteKind::Call,
                policy: registration.policy,
            },
            handler: RouteHandler::SyncHost(registration.handler),
        },
    );
}

pub fn register_host_entry(entry: HostRegistrationEntry) {
    match entry {
        HostRegistrationEntry::Handler(reg) => register_host(reg),
        HostRegistrationEntry::SyncHandler(reg) => register_sync_host(reg),
        HostRegistrationEntry::Channel(reg) => register_channel_handler(reg),
    }
}

/// Authorized lookup for Logic runtime native dispatch (unary or stream).
#[doc(hidden)]
pub fn lookup_host_for_caller(
    name: &str,
    caller: &AuthenticatedCaller,
) -> Option<Arc<dyn HostHandler>> {
    get_host_for_caller(name, caller)
}

/// Authorized lookup for Logic runtime native channel dispatch.
#[doc(hidden)]
pub fn lookup_channel_for_caller(
    name: &str,
    caller: &AuthenticatedCaller,
) -> Option<Arc<dyn ChannelHandler>> {
    let registry = get_route_registry().lock().unwrap();
    registry.channel_for_caller(name, caller)
}

/// Synchronously executes a `#[lingxia::native("ns.method", sync)]` route on the caller thread.
/// In debug/dev builds, warns if execution exceeds 8 ms.
#[doc(hidden)]
pub fn dispatch_host_call_sync(
    name: &str,
    invocation: HostInvocationContext,
    input: Option<String>,
) -> lingxia_error::Result<HostOutput> {
    dispatch_sync(name, invocation, input)
}

/// [`dispatch_host_call_sync`] from the Logic context that issued it, so dev mocks can
/// answer there.
#[doc(hidden)]
#[cfg(feature = "js-appservice")]
pub fn dispatch_host_call_sync_from_logic(
    logic: &rong::JSContext,
    name: &str,
    invocation: HostInvocationContext,
    input: Option<String>,
) -> lingxia_error::Result<HostOutput> {
    #[cfg(feature = "automation")]
    if let Some(hook) = native_mocks::hook() {
        let real = {
            let registry = get_route_registry().lock().unwrap();
            let real = registry.sync_host_for_caller(name, invocation.caller());
            if real.is_none() && registry.routes.contains_key(name) {
                None
            } else {
                Some(real)
            }
        };
        if let Some(real) = real {
            return hook.call_sync(logic, name, invocation, input, real);
        }
    }
    let _ = logic;
    dispatch_sync(name, invocation, input)
}

fn dispatch_sync(
    name: &str,
    invocation: HostInvocationContext,
    input: Option<String>,
) -> lingxia_error::Result<HostOutput> {
    let handler = {
        let registry = get_route_registry().lock().unwrap();
        registry.sync_host_for_caller(name, invocation.caller())
    };
    let Some(handler) = handler else {
        return Err(lingxia_error::Error::not_found(format!(
            "sync native route '{name}' is not registered or not authorized"
        )));
    };
    let appid = invocation.lxapp().appid.clone();
    let started = std::time::Instant::now();
    let result = handler.call_sync(invocation, input);
    if cfg!(debug_assertions) {
        let elapsed_ms = started.elapsed().as_millis();
        if elapsed_ms > 8 {
            crate::warn!(
                "sync native route '{name}' took {elapsed_ms}ms (> 8ms budget); move I/O or heavy work to an async route"
            )
            .with_appid(appid);
        }
    }
    result
}

pub(crate) fn get_host_for_caller(
    name: &str,
    caller: &AuthenticatedCaller,
) -> Option<Arc<dyn HostHandler>> {
    let registry = get_route_registry();
    let registry = registry.lock().unwrap();
    // Every native caller looks routes up here, so dev mocks answer Logic, View and WebView
    // calls alike, even for a route no host registered.
    #[cfg(all(feature = "automation", feature = "js-appservice"))]
    if native_mocks::hook().is_some() {
        let real = registry.host_for_caller(name, caller);
        if real.is_none() && registry.routes.contains_key(name) {
            return None;
        }
        return Some(Arc::new(native_mocks::Mocked {
            route: name.to_string(),
            real,
        }));
    }
    registry.host_for_caller(name, caller)
}

/// Returns a caller-filtered snapshot of production route metadata.
pub fn effective_route_inventory(
    caller: &AuthenticatedCaller,
) -> HashMap<String, EffectiveRouteMetadata> {
    get_route_registry()
        .lock()
        .unwrap()
        .inventory_for_caller(caller)
}

/// Ready schema derived from the same effective inventory used by dispatch.
pub struct HostRouteSchema {
    pub methods: HashMap<String, &'static str>,
    pub channels: Vec<String>,
}

impl HostRouteSchema {
    fn from_inventory(inventory: HashMap<String, EffectiveRouteMetadata>) -> Self {
        let mut methods = HashMap::new();
        let mut channels = Vec::new();
        for (name, metadata) in inventory {
            match metadata.kind() {
                HostRouteKind::Call => {
                    methods.insert(name, "call");
                }
                HostRouteKind::Stream => {
                    methods.insert(name, "stream");
                }
                HostRouteKind::Channel => channels.push(name),
            }
        }
        channels.sort();
        Self { methods, channels }
    }
}

pub fn host_route_schema(caller: &AuthenticatedCaller) -> HostRouteSchema {
    get_route_registry()
        .lock()
        .unwrap()
        .schema_for_caller(caller)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("route '{name}' was registered with conflicting audiences {first:?} and {second:?}")]
pub struct RoutePolicyConflict {
    pub name: String,
    pub first: RouteAudience,
    pub second: RouteAudience,
}

/// Read one route's immutable admission policy without cloning or invoking its
/// handler. The unified registry rejects every duplicate before it can replace
/// the first route, so a readable record always has one sealed policy.
pub fn route_policy(name: &str) -> Result<Option<EffectiveRoutePolicy>, RoutePolicyConflict> {
    Ok(get_route_registry()
        .lock()
        .unwrap()
        .routes
        .get(name)
        .map(|route| route.metadata.policy()))
}

/// A route's input. With none sent, an `Option` payload is `None`; any other is missing.
pub fn parse_input<T: DeserializeOwned>(input: Option<&str>) -> lingxia_error::Result<T> {
    match input {
        Some(json) => serde_json::from_str(json)
            .map_err(|e| lingxia_error::Error::invalid_arg(format!("Invalid input JSON: {}", e))),
        None => serde_json::from_value(serde_json::Value::Null)
            .map_err(|_| lingxia_error::Error::invalid_arg("Missing input")),
    }
}

pub fn serialize_result<T: Serialize>(
    result: lingxia_error::Result<T>,
) -> lingxia_error::Result<HostOutput> {
    let value = result?;
    serde_json::to_string(&value)
        .map(HostOutput::Json)
        .map_err(|e| lingxia_error::Error::internal(e.to_string()))
}

/// Sends the events of a `#[native(..., stream)]` route; the route's return value is the result.
pub struct Progress<T> {
    tx: mpsc::UnboundedSender<lingxia_error::Result<HostStreamItem>>,
    canceled: Arc<AtomicBool>,
    _marker: PhantomData<fn(T)>,
}

impl<T> Clone for Progress<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            canceled: Arc::clone(&self.canceled),
            _marker: PhantomData,
        }
    }
}

impl<T: Serialize> Progress<T> {
    /// Sends one event; fails with `E_ABORT` once the caller has canceled.
    pub fn send(&self, event: T) -> lingxia_error::Result<()> {
        if self.is_canceled() {
            return Err(lingxia_error::Error::aborted("Canceled"));
        }
        let payload = serde_json::to_string(&event)
            .map_err(|e| lingxia_error::Error::internal(e.to_string()))?;
        self.tx
            .send(Ok(HostStreamItem::Event(payload)))
            .map_err(|_| lingxia_error::Error::aborted("Canceled"))
    }

    /// Whether the caller has canceled. An `async fn` route is dropped at its next
    /// `.await` instead; a plain `fn` route checks this between steps.
    pub fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::Acquire) || self.tx.is_closed()
    }
}

#[doc(hidden)]
pub mod __stream {
    use super::*;

    /// Runs a stream route: its events, then its return value as the result.
    /// On cancel the route is dropped and the call fails with `E_ABORT`.
    pub fn run<T, R, F, Fut>(mut cancel: HostCancel, start: F) -> HostOutput
    where
        F: FnOnce(Progress<T>) -> Fut,
        Fut: Future<Output = lingxia_error::Result<R>> + Send + 'static,
        R: Serialize,
    {
        let (tx, rx) = mpsc::unbounded_channel();
        let canceled = Arc::new(AtomicBool::new(false));
        let work = start(Progress {
            tx: tx.clone(),
            canceled: Arc::clone(&canceled),
            _marker: PhantomData,
        });
        __native::spawn(async move {
            let last = tokio::select! {
                biased;
                _ = &mut cancel => {
                    canceled.store(true, Ordering::Release);
                    Err(lingxia_error::Error::aborted("Canceled"))
                }
                result = work => result.and_then(|value| {
                    serde_json::to_string(&value)
                        .map(HostStreamItem::Return)
                        .map_err(|e| lingxia_error::Error::internal(e.to_string()))
                }),
            };
            let _ = tx.send(last);
        });
        // Ends at the result even while a canceled plain `fn` still holds a `Progress`.
        HostOutput::Stream(Box::pin(futures::stream::unfold(
            Some(rx),
            |rx| async move {
                let mut rx = rx?;
                let item = rx.recv().await?;
                let last = !matches!(item, Ok(HostStreamItem::Event(_)));
                Some((item, (!last).then_some(rx)))
            },
        )))
    }

    /// Forwards a watch route's events until the stream ends or the caller cancels.
    pub fn watch<S, T>(events: S, cancel: HostCancel) -> HostOutput
    where
        S: Stream<Item = T> + Send + 'static,
        T: Serialize,
    {
        use futures::StreamExt;
        HostOutput::Stream(Box::pin(events.take_until(cancel).map(|event| {
            serde_json::to_string(&event)
                .map(HostStreamItem::Event)
                .map_err(|e| lingxia_error::Error::internal(e.to_string()))
        })))
    }
}

pub async fn await_or_cancel<T>(
    cancel: &mut HostCancel,
    fut: impl Future<Output = lingxia_error::Result<T>>,
) -> lingxia_error::Result<T> {
    tokio::select! {
        _ = cancel => Err(lingxia_error::Error::aborted("Canceled")),
        res = fut => res,
    }
}

/// Inbound message from the View layer delivered to the channel handler.
pub(crate) enum RawChannelInbound {
    Data(String),
    /// `error` is set when the channel ended in failure.
    Close {
        error: Option<lingxia_error::Error>,
    },
}

/// Typed inbound message received from [`ChannelContext::recv_json`].
pub enum ChannelMessage<T> {
    Data(T),
    /// `error` is set when the channel ended in failure.
    Close {
        error: Option<lingxia_error::Error>,
    },
}

/// Outbound message from the channel handler to the View layer.
pub(crate) enum ChannelOutbound {
    Data(String),
    /// `error` is set when the channel ended in failure.
    Close {
        error: Option<lingxia_error::Error>,
    },
}

/// Outbound channel frame exposed to Logic runtime native channel dispatch.
#[doc(hidden)]
pub enum LogicChannelOutbound {
    Data(String),
    /// `error` is set when the channel ended in failure.
    Close {
        error: Option<lingxia_error::Error>,
    },
}

/// Inbound channel sender held by Logic runtime native channel dispatch. Its clones share one
/// close: the caller, a removed page and an ending Logic may all send it, and the first counts.
#[doc(hidden)]
#[derive(Clone)]
pub struct LogicChannelInbound {
    tx: mpsc::UnboundedSender<RawChannelInbound>,
    closed: Arc<AtomicBool>,
}

impl LogicChannelInbound {
    pub fn send_data(&self, json: String) {
        if !self.closed.load(Ordering::Acquire) {
            let _ = self.tx.send(RawChannelInbound::Data(json));
        }
    }

    pub fn send_close(&self, error: Option<lingxia_error::Error>) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            let _ = self.tx.send(RawChannelInbound::Close { error });
        }
    }

    /// Resolves once the route has let go of the channel.
    pub async fn route_ended(&self) {
        self.tx.closed().await;
    }
}

/// Context passed to a channel handler when a channel is opened.
///
/// Handlers receive messages via [`recv`](Self::recv) and push messages back
/// via [`send`](Self::send). Dropping or calling [`close`](Self::close) ends
/// the channel from the Logic side.
pub struct ChannelContext<TIn = JsonValue, TOut = TIn> {
    id: String,
    inbound_rx: mpsc::UnboundedReceiver<RawChannelInbound>,
    outbound_tx: mpsc::UnboundedSender<ChannelOutbound>,
    close_on_drop: bool,
    _marker: PhantomData<fn(TIn) -> TOut>,
}

impl<TIn, TOut> ChannelContext<TIn, TOut> {
    /// The channel identifier (matches the `id` field in the wire protocol).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Creates a `ChannelContext` pair for in-process Logic runtime native channel dispatch.
    #[doc(hidden)]
    pub fn for_logic(
        id: String,
    ) -> (
        ChannelContext<JsonValue, JsonValue>,
        LogicChannelInbound,
        mpsc::UnboundedReceiver<LogicChannelOutbound>,
    ) {
        let (inbound_tx, inbound_rx) = mpsc::unbounded_channel();
        let (outbound_tx, mut raw_outbound_rx) = mpsc::unbounded_channel();
        let (logic_out_tx, logic_out_rx) = mpsc::unbounded_channel();
        __native::spawn(async move {
            while let Some(item) = raw_outbound_rx.recv().await {
                let mapped = match item {
                    ChannelOutbound::Data(json) => LogicChannelOutbound::Data(json),
                    ChannelOutbound::Close { error } => LogicChannelOutbound::Close { error },
                };
                if logic_out_tx.send(mapped).is_err() {
                    break;
                }
            }
        });
        let ctx = ChannelContext {
            id,
            inbound_rx,
            outbound_tx,
            close_on_drop: true,
            _marker: PhantomData,
        };
        let inbound = LogicChannelInbound {
            tx: inbound_tx,
            closed: Arc::new(AtomicBool::new(false)),
        };
        (ctx, inbound, logic_out_rx)
    }

    #[doc(hidden)]
    pub fn with_types<TNextIn, TNextOut>(mut self) -> ChannelContext<TNextIn, TNextOut> {
        let (dummy_inbound_tx, dummy_inbound_rx) = mpsc::unbounded_channel();
        let (dummy_outbound_tx, _dummy_outbound_rx) = mpsc::unbounded_channel();
        let id = std::mem::take(&mut self.id);
        let inbound_rx = std::mem::replace(&mut self.inbound_rx, dummy_inbound_rx);
        let outbound_tx = std::mem::replace(&mut self.outbound_tx, dummy_outbound_tx);
        let close_on_drop = self.close_on_drop;
        self.close_on_drop = false;
        drop(dummy_inbound_tx);

        ChannelContext {
            id,
            inbound_rx,
            outbound_tx,
            close_on_drop,
            _marker: PhantomData,
        }
    }

    pub(crate) async fn recv_raw(&mut self) -> Option<RawChannelInbound> {
        self.inbound_rx.recv().await
    }

    pub(crate) fn send_raw_json(&self, payload_json: String) -> lingxia_error::Result<()> {
        self.outbound_tx
            .send(ChannelOutbound::Data(payload_json))
            .map_err(|_| lingxia_error::Error::internal("Channel closed"))
    }

    #[doc(hidden)]
    pub fn close_handle(&self) -> ChannelCloseHandle {
        ChannelCloseHandle {
            outbound_tx: self.outbound_tx.clone(),
        }
    }

    #[doc(hidden)]
    pub fn disable_close_on_drop(&mut self) {
        self.close_on_drop = false;
    }
}

impl<TIn, TOut> ChannelContext<TIn, TOut>
where
    TIn: DeserializeOwned,
    TOut: Serialize,
{
    /// Receive the next inbound message from the view.
    ///
    /// Returns `None` when the channel has been closed from the View side or
    /// the session was reset.
    pub async fn recv(&mut self) -> lingxia_error::Result<Option<ChannelMessage<TIn>>> {
        match self.recv_raw().await {
            Some(RawChannelInbound::Data(payload_json)) => {
                let payload = serde_json::from_str(&payload_json).map_err(|e| {
                    lingxia_error::Error::invalid_arg(format!(
                        "Invalid channel payload JSON: {}",
                        e
                    ))
                })?;
                Ok(Some(ChannelMessage::Data(payload)))
            }
            Some(RawChannelInbound::Close { error }) => Ok(Some(ChannelMessage::Close { error })),
            None => Ok(None),
        }
    }

    /// Send a JSON-serialisable payload to the view.
    pub fn send(&self, payload: TOut) -> lingxia_error::Result<()> {
        let payload_json = serde_json::to_string(&payload)
            .map_err(|e| lingxia_error::Error::internal(e.to_string()))?;
        self.send_raw_json(payload_json)
    }
}

impl<TIn, TOut> ChannelContext<TIn, TOut> {
    /// Close the channel cleanly from the Logic side.
    pub fn close(mut self) {
        self.close_on_drop = false;
        let _ = self
            .outbound_tx
            .send(ChannelOutbound::Close { error: None });
    }

    /// Close the channel because it failed; the View's close event carries `error`.
    pub fn close_with(mut self, error: impl Into<lingxia_error::Error>) {
        self.close_on_drop = false;
        let _ = self.outbound_tx.send(ChannelOutbound::Close {
            error: Some(error.into()),
        });
    }
}

impl<TIn, TOut> Drop for ChannelContext<TIn, TOut> {
    fn drop(&mut self) {
        if !self.close_on_drop {
            return;
        }
        let _ = self
            .outbound_tx
            .send(ChannelOutbound::Close { error: None });
    }
}

#[doc(hidden)]
pub struct ChannelCloseHandle {
    outbound_tx: mpsc::UnboundedSender<ChannelOutbound>,
}

impl ChannelCloseHandle {
    pub fn close(&self) {
        let _ = self
            .outbound_tx
            .send(ChannelOutbound::Close { error: None });
    }

    pub fn close_with(&self, error: impl Into<lingxia_error::Error>) {
        let _ = self.outbound_tx.send(ChannelOutbound::Close {
            error: Some(error.into()),
        });
    }
}

/// Bridge-internal sender half for a host channel. Held in `PageBridgeState`
/// so inbound wire messages can be forwarded to the handler's `ChannelContext`.
pub(crate) struct ChannelContextSender {
    inbound_tx: mpsc::UnboundedSender<RawChannelInbound>,
}

impl ChannelContextSender {
    pub(crate) fn send_data(&self, payload_json: String) {
        let _ = self.inbound_tx.send(RawChannelInbound::Data(payload_json));
    }

    pub(crate) fn send_close(&self, error: Option<lingxia_error::Error>) {
        let _ = self.inbound_tx.send(RawChannelInbound::Close { error });
    }
}

/// Channel handler trait — invoked when a View opens a host channel.
pub trait ChannelHandler: Send + Sync + 'static {
    /// Called once when the channel is opened. The implementation must spawn
    /// its own async task if it needs to do async work (e.g. via
    /// `tokio::task::spawn`). The method is synchronous so the bridge is not
    /// blocked waiting for the handler.
    fn on_open(
        &self,
        invocation: HostInvocationContext,
        ctx: ChannelContext,
        params: Option<String>,
    );
}

/// A channel handler ready to be inserted into the effective route inventory.
pub struct ChannelRegistration {
    namespace: &'static str,
    method: &'static str,
    handler: Arc<dyn ChannelHandler>,
    policy: EffectiveRoutePolicy,
}

impl ChannelRegistration {
    pub fn new(
        namespace: &'static str,
        method: &'static str,
        audience: RouteAudience,
        handler: Arc<dyn ChannelHandler>,
    ) -> Self {
        Self {
            namespace,
            method,
            handler,
            policy: EffectiveRoutePolicy::new(audience),
        }
    }

    pub const fn policy(&self) -> EffectiveRoutePolicy {
        self.policy
    }

    pub const fn audience(&self) -> RouteAudience {
        self.policy.audience()
    }
}

pub fn register_channel_handler(registration: ChannelRegistration) {
    validate_host_namespace(registration.namespace);
    let key = format!("{}.{}", registration.namespace, registration.method);
    register_effective_route(
        key,
        EffectiveRouteRecord {
            metadata: EffectiveRouteMetadata {
                kind: HostRouteKind::Channel,
                policy: registration.policy,
            },
            handler: RouteHandler::Channel(registration.handler),
        },
    );
}

pub(crate) fn get_channel_handler_for_caller(
    name: &str,
    caller: &AuthenticatedCaller,
) -> Option<Arc<dyn ChannelHandler>> {
    let registry = get_route_registry();
    let registry = registry.lock().unwrap();
    registry.channel_for_caller(name, caller)
}

/// Create a linked `(ChannelContext, ChannelContextSender, outbound_rx)` triple.
///
/// - `ChannelContext` goes to the handler.
/// - `ChannelContextSender` is stored in `PageBridgeState`.
/// - `outbound_rx` is consumed by the bridge's outbound forwarding task.
pub(crate) fn new_channel_context(
    id: String,
) -> (
    ChannelContext,
    ChannelContextSender,
    mpsc::UnboundedReceiver<ChannelOutbound>,
) {
    let (inbound_tx, inbound_rx) = mpsc::unbounded_channel();
    let (outbound_tx, outbound_rx) = mpsc::unbounded_channel();
    let ctx = ChannelContext {
        id,
        inbound_rx,
        outbound_tx,
        close_on_drop: true,
        _marker: PhantomData,
    };
    let sender = ChannelContextSender { inbound_tx };
    (ctx, sender, outbound_rx)
}

/// Register built-in Host API set.
///
/// Bootstrap invokes this before static target validation so Host API
/// definitions are owned by `lingxia-lxapp` and their policy is inspectable
/// before any lxapp runtime exists.
#[doc(hidden)]
pub fn register_builtin_routes() {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        device::register_all();
        navigation::register_all();
        #[cfg(all(feature = "automation", feature = "webview"))]
        embedded_document_probe::register_all();
        navigator::register_all();
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_omitted_input_is_none_for_an_optional_payload_and_missing_otherwise() {
        #[derive(Debug, serde::Deserialize)]
        struct Input {
            #[allow(dead_code)]
            count: Option<u32>,
        }
        let omitted: Option<Input> = super::parse_input(None).unwrap();
        assert!(omitted.is_none());
        let error = super::parse_input::<Input>(None).unwrap_err();
        assert_eq!(error.message(), "Missing input");
        let sent: Option<Input> = super::parse_input(Some("{}")).unwrap();
        assert!(sent.is_some());
    }

    use super::*;
    use crate::appservice::LxAppWorkers;
    use crate::register_synthetic_lxapp;
    use lingxia_platform::Platform;
    use uuid::Uuid;

    #[test]
    fn native_resource_issuer_cannot_expand_manifest_requests() {
        let mut grants = HashSet::new();
        let mut authority = NativeHostRuntimeAuthority::for_test(
            "same.app",
            7,
            AppSessionClass::ControlApp,
            [AppResourceGrant::Downloads],
            &mut grants,
        );
        assert!(authority.requested(AppResourceGrant::Downloads));
        assert!(!authority.grant(AppResourceGrant::Automation));
        assert!(authority.grant(AppResourceGrant::Downloads));
        assert_eq!(grants, HashSet::from([AppResourceGrant::Downloads]));
    }

    #[test]
    fn devtools_authority_is_manifest_bounded_and_automation_only() {
        for requested in [
            Vec::new(),
            vec![AppResourceGrant::Automation],
            vec![AppResourceGrant::AutomationHost],
            vec![AppResourceGrant::Downloads],
        ] {
            let mut grants = HashSet::new();
            let mut authority = NativeDevtoolsAuthority::for_test(
                "same.app",
                21,
                AppSessionClass::StandardApp,
                requested.clone(),
                &mut grants,
            );
            authority.grant_automation();
            assert!(!authority.grant(AppResourceGrant::Downloads));
            assert_eq!(
                grants,
                requested
                    .into_iter()
                    .filter(|grant| matches!(
                        grant,
                        AppResourceGrant::Automation | AppResourceGrant::AutomationHost
                    ))
                    .collect()
            );
        }
    }

    fn same_app_id_with_different_classes() -> (tempfile::TempDir, Arc<LxApp>, Arc<LxApp>) {
        let root = tempfile::tempdir().expect("test app root");
        let runtime = Arc::new(
            Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .expect("test platform"),
        );
        let workers = LxAppWorkers::init(1).unwrap();
        let app_id = format!("app.lingxia.scope-test.{}", Uuid::new_v4());
        register_synthetic_lxapp(app_id.clone());
        // A test session has no manifest to declare the extensions it calls.
        crate::lxapp::declare_every_extension_for_test(&app_id);
        let mut standard = LxApp::new_with_session_class_for_test(
            app_id.clone(),
            Arc::clone(&runtime),
            Arc::clone(&workers),
            AppSessionClass::StandardApp,
        )
        .expect("standard app");
        standard.approve_unrestricted_permissions_for_test();
        let standard = Arc::new(standard);
        standard.bind_arc();
        standard.set_status(LxAppSessionStatus::Opened);
        let mut control = LxApp::new_with_session_class_for_test(
            app_id,
            runtime,
            workers,
            AppSessionClass::ControlApp,
        )
        .expect("control app");
        control.approve_unrestricted_permissions_for_test();
        let control = Arc::new(control);
        control.bind_arc();
        control.set_status(LxAppSessionStatus::Opened);
        (root, standard, control)
    }

    #[cfg(not(windows))]
    #[tokio::test]
    async fn native_resource_grants_wait_for_the_registry_snapshot() {
        use crate::provider::LxAppPermissions;

        let root = tempfile::tempdir().expect("test app root");
        let runtime = Arc::new(
            Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .expect("test platform"),
        );
        let workers = LxAppWorkers::init(1).unwrap();
        let app_id = format!("app.lingxia.grant-late.{}", Uuid::new_v4());
        register_synthetic_lxapp(app_id.clone());
        // A test session has no manifest to declare the extensions it calls.
        crate::lxapp::declare_every_extension_for_test(&app_id);
        let mut app = LxApp::new_with_session_class_for_test(
            app_id,
            runtime,
            workers,
            AppSessionClass::StandardApp,
        )
        .expect("app");
        let pending_grant = app.defer_permissions_for_test();
        let app = Arc::new(app);
        app.bind_arc();
        app.set_status(LxAppSessionStatus::Opened);

        assert!(!app.permissions_ready());
        super::seal_app_resource_grants(&app);
        assert!(
            !app.resource_grants_sealed_for_test(),
            "pending deny must not occupy the OnceLock"
        );
        assert!(
            !app.has_security_privilege(&crate::LxAppSecurityPrivilege::new("downloads").unwrap())
        );

        pending_grant.resolve(Some(LxAppPermissions::privileges(["downloads"])));
        app.wait_permissions_ready().await;
        assert!(app.permissions_ready());
        assert!(app.resource_grants_sealed_for_test());
        assert!(
            app.has_security_privilege(&crate::LxAppSecurityPrivilege::new("downloads").unwrap())
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_plain_fn_route_runs_off_the_calling_thread_and_keeps_its_error_codes() {
        let caller = std::thread::current().id();
        let ran_on =
            __native::call_blocking(|| Ok::<_, lingxia_error::Error>(std::thread::current().id()))
                .await
                .expect("blocking result");
        assert_ne!(ran_on, caller);

        let err = __native::call_blocking(|| {
            Err::<(), _>(lingxia_error::Error::permission_denied("no grant"))
        })
        .await
        .expect_err("route error");
        assert_eq!(
            (err.code(), err.message()),
            ("E_PERMISSION_DENIED", "no grant")
        );

        let err = __native::call_blocking(|| {
            __native::result(Err::<(), _>(std::io::Error::other("disk full")))
        })
        .await
        .expect_err("converted error");
        assert_eq!(
            err.code(),
            lingxia_error::Error::from(std::io::Error::other("x")).code()
        );
    }

    async fn stream_items(output: HostOutput) -> Vec<String> {
        use futures::StreamExt;
        let HostOutput::Stream(stream) = output else {
            panic!("expected a stream");
        };
        stream
            .map(|item| match item {
                Ok(HostStreamItem::Event(json)) => format!("event {json}"),
                Ok(HostStreamItem::Return(json)) => format!("return {json}"),
                Err(err) => format!("error {}", err.code()),
            })
            .collect()
            .await
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_stream_sends_its_events_then_its_return_value() {
        let (_cancel_tx, cancel) = oneshot::channel();
        let output = __stream::run(cancel, |progress: Progress<u32>| async move {
            progress.send(1)?;
            progress.send(2)?;
            Ok("done")
        });
        assert_eq!(
            stream_items(output).await,
            ["event 1", "event 2", "return \"done\""]
        );

        let (_cancel_tx, cancel) = oneshot::channel();
        let output = __stream::run(cancel, |progress: Progress<u32>| async move {
            progress.send(1)?;
            Err::<(), _>(lingxia_error::Error::permission_denied("no grant"))
        });
        assert_eq!(
            stream_items(output).await,
            ["event 1", "error E_PERMISSION_DENIED"]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_canceled_stream_ends_at_once_and_refuses_later_events() {
        let (cancel_tx, cancel) = oneshot::channel();
        let (kept_tx, kept_rx) = std::sync::mpsc::channel();
        let output = __stream::run(cancel, move |progress: Progress<u32>| {
            // Stands in for a plain `fn` route still running on its blocking thread.
            kept_tx.send(progress.clone()).unwrap();
            std::future::pending::<lingxia_error::Result<()>>()
        });
        let kept = kept_rx.recv().unwrap();
        assert!(!kept.is_canceled());
        cancel_tx.send(()).unwrap();
        assert_eq!(stream_items(output).await, ["error E_ABORT"]);
        assert!(kept.is_canceled());
        assert_eq!(kept.send(1).unwrap_err().code(), "E_ABORT");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_watch_forwards_its_events_until_it_ends_or_is_canceled() {
        use futures::StreamExt;
        let (_cancel_tx, cancel) = oneshot::channel::<()>();
        let output = __stream::watch(futures::stream::iter([1u32, 2]), cancel);
        assert_eq!(stream_items(output).await, ["event 1", "event 2"]);

        let (cancel_tx, cancel) = oneshot::channel();
        let endless = futures::stream::iter([7u32]).chain(futures::stream::pending());
        let HostOutput::Stream(mut stream) = __stream::watch(endless, cancel) else {
            panic!("expected a stream");
        };
        assert!(
            matches!(stream.next().await, Some(Ok(HostStreamItem::Event(json))) if json == "7")
        );
        cancel_tx.send(()).unwrap();
        assert!(stream.next().await.is_none());
    }

    static OPENS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static DROPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static FAIL_NEXT_OPEN: AtomicBool = AtomicBool::new(false);

    struct Pool;

    impl FromLxApp for Pool {
        async fn open(_app: &LxApp) -> lingxia_error::Result<Self> {
            OPENS.fetch_add(1, Ordering::SeqCst);
            tokio::task::yield_now().await;
            if FAIL_NEXT_OPEN.swap(false, Ordering::SeqCst) {
                return Err(lingxia_error::Error::io("disk not ready"));
            }
            Ok(Pool)
        }
    }

    impl Drop for Pool {
        fn drop(&mut self) {
            DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn a_logic_function_argument_is_the_hosts_own_routes_alone() {
        let (_root, standard, _control) = same_app_id_with_different_classes();
        let caller = AuthenticatedCaller::for_lxapp(&standard);
        let mut invocation =
            HostInvocationContext::for_dispatch(Arc::clone(&standard), &caller, None)
                .expect("matching scope");
        let missing = crate::appservice::LogicFunction::__acquire(&invocation).unwrap_err();
        assert_eq!(missing.code(), "E_INVALID_ARG");
        invocation.extension = Some("test.ext");
        let refused = crate::appservice::LogicFunction::__acquire(&invocation).unwrap_err();
        assert_eq!(refused.code(), "E_INVALID_STATE");
        assert!(
            refused.message().contains("native extension"),
            "{refused:?}"
        );
    }

    #[tokio::test]
    async fn lxapp_state_opens_once_retries_a_failure_and_drops_with_the_lxapp() {
        let (_root, standard, _control) = same_app_id_with_different_classes();
        let caller = AuthenticatedCaller::for_lxapp(&standard);
        let invocation = HostInvocationContext::for_dispatch(Arc::clone(&standard), &caller, None)
            .expect("matching scope");

        FAIL_NEXT_OPEN.store(true, Ordering::SeqCst);
        let failed = LxAppState::<Pool>::__acquire(&invocation).await;
        assert_eq!(
            failed.err().map(|e| e.code().to_string()).as_deref(),
            Some("E_IO")
        );
        assert_eq!(OPENS.load(Ordering::SeqCst), 1);

        let (a, b) = tokio::join!(
            LxAppState::<Pool>::__acquire(&invocation),
            LxAppState::<Pool>::__acquire(&invocation)
        );
        let (a, b) = (a.expect("opened"), b.expect("shared"));
        assert!(std::ptr::eq(&*a, &*b));
        assert_eq!(
            OPENS.load(Ordering::SeqCst),
            2,
            "one open after the failed one"
        );
        drop((a, b));

        standard.session.cancel();
        standard.lxapp_states.clear();
        assert_eq!(DROPS.load(Ordering::SeqCst), 1);
        let closed = LxAppState::<Pool>::__acquire(&invocation).await;
        assert!(closed.is_err_and(|e| e.message().contains("has closed")));
    }

    struct ThreadRecordingSyncHandler(Arc<Mutex<Option<std::thread::ThreadId>>>);

    impl SyncHostHandler for ThreadRecordingSyncHandler {
        fn call_sync(
            &self,
            _invocation: HostInvocationContext,
            _input: Option<String>,
        ) -> lingxia_error::Result<HostOutput> {
            *self.0.lock().unwrap() = Some(std::thread::current().id());
            Ok(HostOutput::Json("null".to_string()))
        }
    }

    #[test]
    fn a_sync_route_runs_on_the_calling_thread() {
        let (_root, standard, _control) = same_app_id_with_different_classes();
        let ran_on = Arc::new(Mutex::new(None));
        register_sync_host(SyncHostRegistration::new(
            "syncthread",
            "where",
            RouteAudience::AppSessionOnly,
            Arc::new(ThreadRecordingSyncHandler(Arc::clone(&ran_on))),
        ));
        let caller = AuthenticatedCaller::for_lxapp(&standard);
        let invocation =
            HostInvocationContext::for_dispatch(standard, &caller, None).expect("matching scope");
        dispatch_host_call_sync("syncthread.where", invocation, None).expect("sync result");
        assert_eq!(*ran_on.lock().unwrap(), Some(std::thread::current().id()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_panicking_plain_fn_route_fails_as_internal() {
        let err = __native::call_blocking(|| -> lingxia_error::Result<()> { panic!("boom") })
            .await
            .expect_err("panic is an error");
        assert_eq!(err.code(), "E_INTERNAL");
        assert!(err.message().contains("boom"), "{}", err.message());
    }

    struct TestHostHandler;

    impl HostHandler for TestHostHandler {
        fn call<'a>(
            &'a self,
            _invocation: HostInvocationContext,
            _input: Option<String>,
            _cancel: HostCancel,
        ) -> HostFuture<'a> {
            Box::pin(async { Ok(HostOutput::Json("null".to_string())) })
        }
    }

    struct TestChannelHandler;

    impl ChannelHandler for TestChannelHandler {
        fn on_open(
            &self,
            _invocation: HostInvocationContext,
            _ctx: ChannelContext,
            _params: Option<String>,
        ) {
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    struct ObservedScope {
        class: AppSessionClass,
        app_id: String,
        session_id: u64,
    }

    fn observe_scope(invocation: &HostInvocationContext) -> ObservedScope {
        let caller = invocation.caller();
        let (class, scope) = (caller.session_class(), caller.app_scope());
        ObservedScope {
            class,
            app_id: scope.identity().app_id().to_string(),
            session_id: scope.identity().session_id(),
        }
    }

    struct ScopeRecordingHostHandler {
        observed: Arc<Mutex<Vec<ObservedScope>>>,
    }

    impl HostHandler for ScopeRecordingHostHandler {
        fn call<'a>(
            &'a self,
            invocation: HostInvocationContext,
            _input: Option<String>,
            _cancel: HostCancel,
        ) -> HostFuture<'a> {
            Box::pin(async move {
                self.observed
                    .lock()
                    .unwrap()
                    .push(observe_scope(&invocation));
                Ok(HostOutput::Json("null".to_string()))
            })
        }
    }

    struct ScopeRecordingChannelHandler {
        observed: Arc<Mutex<Vec<ObservedScope>>>,
    }

    impl ChannelHandler for ScopeRecordingChannelHandler {
        fn on_open(
            &self,
            invocation: HostInvocationContext,
            _ctx: ChannelContext,
            _params: Option<String>,
        ) {
            self.observed
                .lock()
                .unwrap()
                .push(observe_scope(&invocation));
        }
    }

    #[tokio::test]
    async fn invocation_context_carries_native_scope_to_unary_stream_and_channel_handlers() {
        let (_root, standard, control) = same_app_id_with_different_classes();
        let standard_caller = AuthenticatedCaller::for_lxapp(&standard);
        let control_caller = AuthenticatedCaller::for_lxapp(&control);

        assert!(
            HostInvocationContext::for_dispatch(Arc::clone(&control), &standard_caller, None)
                .is_none()
        );

        let host_observed = Arc::new(Mutex::new(Vec::new()));
        let host_handler = Arc::new(ScopeRecordingHostHandler {
            observed: Arc::clone(&host_observed),
        });
        let stream_registration = HostRegistration::stream(
            "scope",
            "stream",
            RouteAudience::AppSessionOnly,
            host_handler.clone(),
        );
        assert_eq!(stream_registration.kind, HostMethodKind::Stream);

        for (app, caller) in [
            (Arc::clone(&standard), &standard_caller),
            (Arc::clone(&control), &control_caller),
        ] {
            let invocation =
                HostInvocationContext::for_dispatch(app, caller, None).expect("matching scope");
            let (_cancel_tx, cancel) = oneshot::channel();
            host_handler
                .call(invocation, None, cancel)
                .await
                .expect("handler result");
        }

        let channel_observed = Arc::new(Mutex::new(Vec::new()));
        let channel_handler = ScopeRecordingChannelHandler {
            observed: Arc::clone(&channel_observed),
        };
        for (index, (app, caller)) in [
            (Arc::clone(&standard), &standard_caller),
            (Arc::clone(&control), &control_caller),
        ]
        .into_iter()
        .enumerate()
        {
            let invocation =
                HostInvocationContext::for_dispatch(app, caller, None).expect("matching scope");
            let (channel, _sender, _outbound) = new_channel_context(format!("scope-{index}"));
            channel_handler.on_open(invocation, channel, None);
        }

        let host_observed = host_observed.lock().unwrap();
        let channel_observed = channel_observed.lock().unwrap();
        assert_eq!(host_observed.as_slice(), channel_observed.as_slice());
        assert_eq!(host_observed.len(), 2);
        assert_eq!(host_observed[0].app_id, host_observed[1].app_id);
        assert_ne!(host_observed[0].session_id, host_observed[1].session_id);
        assert_eq!(host_observed[0].class, AppSessionClass::StandardApp);
        assert_eq!(host_observed[1].class, AppSessionClass::ControlApp);
    }

    #[test]
    fn same_app_id_does_not_share_storage_or_native_resource_grants_between_sessions() {
        let (_root, standard, control) = same_app_id_with_different_classes();
        let standard_caller = AuthenticatedCaller::for_lxapp(&standard);
        let control_caller = AuthenticatedCaller::for_lxapp(&control);
        let standard_scope = standard_caller.app_scope();
        let control_scope = control_caller.app_scope();

        assert_eq!(
            standard_scope.identity().app_id(),
            control_scope.identity().app_id()
        );
        assert_ne!(
            standard_scope.identity().session_id(),
            control_scope.identity().session_id()
        );
        assert_eq!(standard_scope.storage().user_data(), standard.user_data_dir);
        assert_eq!(control_scope.storage().temporary(), control.temp_dir);

        let file = standard.temp_dir.join("native-grant.txt");
        std::fs::create_dir_all(&standard.temp_dir).expect("create grant fixture directory");
        std::fs::write(&file, b"scope-owned").expect("write grant fixture");
        let granted = standard
            .grant_transient_file_access(&file)
            .expect("native grant")
            .to_string();
        assert_eq!(
            standard_scope
                .resource_grants()
                .resolve_transient_file(&granted)
                .expect("owner resolves grant"),
            file.canonicalize().expect("canonical grant fixture")
        );
        assert!(
            control_scope
                .resource_grants()
                .resolve_transient_file(&granted)
                .is_err(),
            "same app id must not confer another session's native grant"
        );
    }

    #[test]
    fn picked_directory_grant_resolves_children_but_not_escapes() {
        let (root, standard, control) = same_app_id_with_different_classes();
        let picked = root.path().join("picked");
        std::fs::create_dir_all(picked.join("sub dir")).unwrap();
        std::fs::write(picked.join("sub dir/a.txt"), b"a").unwrap();
        std::fs::write(root.path().join("outside.txt"), b"secret").unwrap();
        let file = picked.join("sub dir/a.txt");

        let dir_grant = standard
            .grant_transient_directory_access(&picked)
            .unwrap()
            .to_string();
        let file_grant = standard
            .grant_transient_file_access(&file)
            .unwrap()
            .to_string();
        let canonical_file = file.canonicalize().unwrap();

        assert_eq!(
            standard
                .resolve_accessible_path(&format!("{dir_grant}/sub%20dir/a.txt"))
                .unwrap(),
            canonical_file
        );
        assert_eq!(
            standard
                .resolve_accessible_path(&format!("{dir_grant}/sub%20dir/"))
                .unwrap(),
            picked.join("sub dir").canonicalize().unwrap()
        );
        for escape in [
            "../outside.txt",
            "sub%20dir/../../outside.txt",
            "sub%20dir/..%2F..%2Foutside.txt",
            "./sub%20dir/a.txt",
            "sub%20dir//a.txt",
            "sub%20dir%5Ca.txt",
            "C:/outside.txt",
            "missing.txt",
        ] {
            assert!(
                standard
                    .resolve_accessible_path(&format!("{dir_grant}/{escape}"))
                    .is_err(),
                "{escape} must not resolve"
            );
        }
        assert!(
            standard
                .resolve_accessible_path(&format!("{file_grant}/a.txt"))
                .is_err(),
            "a file grant has no children"
        );
        assert!(
            control
                .resolve_accessible_path(&format!("{dir_grant}/sub%20dir/a.txt"))
                .is_err(),
            "a directory grant stays session-scoped"
        );

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.path().join("outside.txt"), picked.join("link"))
                .unwrap();
            std::os::unix::fs::symlink(root.path(), picked.join("up")).unwrap();
            std::os::unix::fs::symlink(picked.join("sub dir/a.txt"), picked.join("inner")).unwrap();
            for escape in ["link", "up/outside.txt"] {
                assert!(
                    standard
                        .resolve_accessible_path(&format!("{dir_grant}/{escape}"))
                        .is_err(),
                    "symlink {escape} must not escape the grant"
                );
            }
            assert_eq!(
                standard
                    .resolve_accessible_path(&format!("{dir_grant}/inner"))
                    .unwrap(),
                canonical_file
            );
        }
    }

    #[test]
    fn privileged_resource_grants_are_native_session_bound_and_expire_on_teardown() {
        let (_root, standard, takeover) = same_app_id_with_different_classes();
        let declared_downloads = crate::LxAppSecurityPrivilege::new("downloads").unwrap();
        let declared_host = crate::LxAppSecurityPrivilege::new("host").unwrap();

        assert!(standard.has_security_privilege(&declared_downloads));
        assert!(standard.has_security_privilege(&declared_host));
        assert!(!standard.has_resource_grant(AppResourceGrant::Downloads));
        assert!(!standard.has_resource_grant(AppResourceGrant::AutomationHost));

        standard.seal_resource_grants(HashSet::from([
            AppResourceGrant::Downloads,
            AppResourceGrant::AutomationHost,
        ]));
        assert!(standard.has_resource_grant(AppResourceGrant::Downloads));
        assert!(standard.has_resource_grant(AppResourceGrant::AutomationHost));

        let scope = AuthenticatedCaller::for_lxapp(&standard)
            .app_scope()
            .clone();
        assert!(
            scope
                .resource_grants()
                .contains(AppResourceGrant::Downloads)
        );
        assert!(
            !takeover.has_resource_grant(AppResourceGrant::Downloads),
            "same app id on a different native session must not inherit grants"
        );

        let native = crate::terminal_automation::TerminalAutomationAuthority::native_for_test();
        let surface_id = format!("terminal-session-{}", standard.session_id());
        crate::terminal_automation::publish_snapshot(
            &native,
            &surface_id,
            r#"{"surfaceId":"terminal-session"}"#,
        )
        .unwrap();
        let terminal_authority =
            crate::terminal_automation::TerminalAutomationAuthority::for_lxapp(&standard).unwrap();
        let terminal_handle =
            crate::terminal_automation::bind_surface(&terminal_authority, &surface_id).unwrap();
        assert!(terminal_handle.snapshot().is_ok());

        standard.set_status(LxAppSessionStatus::Closing);
        assert!(!standard.has_resource_grant(AppResourceGrant::Downloads));
        assert!(
            !scope
                .resource_grants()
                .contains(AppResourceGrant::AutomationHost),
            "retained resource handles must fail as teardown begins"
        );
        assert!(terminal_handle.snapshot().is_err());
        crate::terminal_automation::remove_workspace(&native, &surface_id);
    }

    #[test]
    fn terminal_handle_stays_revoked_after_same_app_id_session_takeover() {
        let (_root, original, successor) = same_app_id_with_different_classes();
        original.seal_resource_grants(HashSet::from([AppResourceGrant::AutomationHost]));
        successor.seal_resource_grants(HashSet::from([AppResourceGrant::AutomationHost]));

        let native = crate::terminal_automation::TerminalAutomationAuthority::native_for_test();
        let surface_id = format!("terminal-takeover-{}", original.session_id());
        crate::terminal_automation::publish_snapshot(
            &native,
            &surface_id,
            r#"{"surfaceId":"terminal-takeover"}"#,
        )
        .unwrap();

        let original_authority =
            crate::terminal_automation::TerminalAutomationAuthority::for_lxapp(&original).unwrap();
        let original_handle =
            crate::terminal_automation::bind_surface(&original_authority, &surface_id).unwrap();
        assert!(original_handle.snapshot().is_ok());

        original.set_status(LxAppSessionStatus::Restarting);
        assert!(original_handle.snapshot().is_err());

        let successor_authority =
            crate::terminal_automation::TerminalAutomationAuthority::for_lxapp(&successor).unwrap();
        let successor_handle =
            crate::terminal_automation::bind_surface(&successor_authority, &surface_id).unwrap();
        assert!(successor_handle.snapshot().is_ok());
        assert!(
            original_handle.snapshot().is_err(),
            "a live same-app successor must not reactivate the stale session handle"
        );

        crate::terminal_automation::remove_workspace(&native, &surface_id);
    }

    #[test]
    fn duplicate_same_policy_registration_cannot_replace_the_original_handler() {
        let original: Arc<dyn HostHandler> = Arc::new(TestHostHandler);
        register_host_route(
            "inventory_replacement",
            "same",
            RouteAudience::AppSessionOnly,
            Arc::clone(&original),
        );
        let replacement: Arc<dyn HostHandler> = Arc::new(TestHostHandler);
        let rejected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            register_host_route(
                "inventory_replacement",
                "same",
                RouteAudience::AppSessionOnly,
                Arc::clone(&replacement),
            );
        }));

        assert!(rejected.is_err());
        let active = get_host_for_caller(
            "inventory_replacement.same",
            &AuthenticatedCaller::standard_for_test(80),
        )
        .expect("original handler remains active");
        assert!(Arc::ptr_eq(&active, &original));
        assert!(!Arc::ptr_eq(&active, &replacement));
    }

    #[test]
    fn same_name_across_handler_families_with_conflicting_policy_fails_registration() {
        let original: Arc<dyn HostHandler> = Arc::new(TestHostHandler);
        register_host_route(
            "inventory_cross_family",
            "same",
            RouteAudience::AppSessionOnly,
            Arc::clone(&original),
        );
        let rejected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            register_channel_handler(ChannelRegistration::new(
                "inventory_cross_family",
                "same",
                RouteAudience::ControlSurfaceOnly,
                Arc::new(TestChannelHandler),
            ));
        }));

        assert!(rejected.is_err());
        let caller = AuthenticatedCaller::standard_for_test(85);
        let inventory = effective_route_inventory(&caller);
        assert_eq!(
            inventory["inventory_cross_family.same"].kind(),
            HostRouteKind::Call
        );
        let active = get_host_for_caller("inventory_cross_family.same", &caller)
            .expect("original family remains active");
        assert!(Arc::ptr_eq(&active, &original));
        assert!(get_channel_handler_for_caller("inventory_cross_family.same", &caller).is_none());
    }

    #[test]
    fn duplicate_registration_cannot_change_effective_policy() {
        let mut registry = EffectiveRouteRegistry::new();
        for (index, audience) in [RouteAudience::AppSessionOnly, RouteAudience::ControlAppOnly]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                registry.try_register(
                    "test.route".to_string(),
                    EffectiveRouteRecord {
                        metadata: EffectiveRouteMetadata {
                            kind: HostRouteKind::Call,
                            policy: EffectiveRoutePolicy::new(audience),
                        },
                        handler: RouteHandler::Host(Arc::new(TestHostHandler)),
                    },
                ),
                index == 0,
            );
        }
    }

    #[test]
    fn registration_entry_exposes_its_effective_policy() {
        let handler = HostRegistrationEntry::Handler(HostRegistration::new(
            "test",
            "call",
            RouteAudience::ControlAppOnly,
            Arc::new(TestHostHandler),
        ));
        let channel = HostRegistrationEntry::Channel(ChannelRegistration::new(
            "test",
            "channel",
            RouteAudience::ControlAppOrSurface,
            Arc::new(TestChannelHandler),
        ));

        assert_eq!(handler.audience(), RouteAudience::ControlAppOnly);
        assert_eq!(handler.policy().audience(), RouteAudience::ControlAppOnly);
        assert_eq!(channel.audience(), RouteAudience::ControlAppOrSurface);
        assert_eq!(
            channel.policy().audience(),
            RouteAudience::ControlAppOrSurface
        );
    }

    #[test]
    fn every_production_registration_path_populates_the_shared_inventory() {
        register_host_route(
            "inventory_direct",
            "call",
            RouteAudience::AppSessionOnly,
            Arc::new(TestHostHandler),
        );
        register_host_entry(HostRegistrationEntry::Handler(HostRegistration::stream(
            "inventory_macro",
            "stream",
            RouteAudience::ControlAppOnly,
            Arc::new(TestHostHandler),
        )));
        register_host_entry(HostRegistrationEntry::Channel(ChannelRegistration::new(
            "inventory_macro",
            "channel",
            RouteAudience::ControlAppOnly,
            Arc::new(TestChannelHandler),
        )));

        let standard = effective_route_inventory(&AuthenticatedCaller::standard_for_test(81));
        assert_eq!(
            standard["inventory_direct.call"].kind(),
            HostRouteKind::Call
        );
        assert!(!standard.contains_key("inventory_macro.stream"));
        assert!(!standard.contains_key("inventory_macro.channel"));

        let control = effective_route_inventory(&AuthenticatedCaller::control_for_test(82));
        assert_eq!(
            control["inventory_macro.stream"].kind(),
            HostRouteKind::Stream
        );
        assert_eq!(
            control["inventory_macro.channel"].kind(),
            HostRouteKind::Channel
        );
        assert_eq!(
            control["inventory_macro.channel"].audience(),
            RouteAudience::ControlAppOnly
        );
    }

    #[test]
    fn denied_route_does_not_clone_its_handler() {
        let handler = Arc::new(TestHostHandler);
        let mut registry = EffectiveRouteRegistry::new();
        assert!(registry.try_register(
            "test.control".to_string(),
            EffectiveRouteRecord {
                metadata: EffectiveRouteMetadata {
                    kind: HostRouteKind::Call,
                    policy: EffectiveRoutePolicy::new(RouteAudience::ControlAppOnly),
                },
                handler: RouteHandler::Host(handler.clone()),
            },
        ));
        let baseline = Arc::strong_count(&handler);

        assert!(
            registry
                .host_for_caller("test.control", &AuthenticatedCaller::standard_for_test(83))
                .is_none()
        );
        assert_eq!(Arc::strong_count(&handler), baseline);

        let admitted = registry
            .host_for_caller("test.control", &AuthenticatedCaller::control_for_test(84))
            .expect("control handler");
        assert_eq!(Arc::strong_count(&handler), baseline + 1);
        drop(admitted);
    }

    /// A live standard session; `permissions` is its registry grant, `None` unrestricted.
    fn standard_session(
        permissions: Option<crate::provider::LxAppPermissions>,
    ) -> (tempfile::TempDir, Arc<LxApp>) {
        session_declaring(permissions, true)
    }

    /// `declares_all` stands in for a manifest naming every extension; without it the session
    /// declares none, as a manifest-less production lxapp (a synthetic one) does.
    fn session_declaring(
        permissions: Option<crate::provider::LxAppPermissions>,
        declares_all: bool,
    ) -> (tempfile::TempDir, Arc<LxApp>) {
        session_with(declares_all, |app| match permissions {
            Some(permissions) => app.grant_permissions_for_test(permissions),
            None => app.approve_unrestricted_permissions_for_test(),
        })
    }

    /// A live standard session; `grant` sets its registry grant.
    fn session_with(
        declares_all: bool,
        grant: impl FnOnce(&mut LxApp),
    ) -> (tempfile::TempDir, Arc<LxApp>) {
        let root = tempfile::tempdir().expect("test app root");
        let runtime = Platform::new(
            root.path().join("data").display().to_string(),
            root.path().join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .expect("test platform");
        let app_id = format!("app.lingxia.extension-test.{}", Uuid::new_v4());
        register_synthetic_lxapp(app_id.clone());
        if declares_all {
            crate::lxapp::declare_every_extension_for_test(&app_id);
        }
        let mut app = LxApp::new_with_session_class_for_test(
            app_id,
            Arc::new(runtime),
            LxAppWorkers::init(1).unwrap(),
            AppSessionClass::StandardApp,
        )
        .expect("standard app");
        grant(&mut app);
        let app = Arc::new(app);
        app.bind_arc();
        app.set_status(LxAppSessionStatus::Opened);
        (root, app)
    }

    #[test]
    fn an_extension_route_needs_the_callers_privilege_class() {
        use crate::provider::LxAppPermissions;
        register_host_entry(
            HostRegistrationEntry::Handler(HostRegistration::new(
                "ext_privilege",
                "scan",
                RouteAudience::AppSessionOnly,
                Arc::new(TestHostHandler),
            ))
            .in_extension("com.test.scanner", ExtensionAccess::Default),
        );
        let reaches = |permissions: Option<LxAppPermissions>| {
            let (_root, app) = standard_session(permissions);
            let caller = AuthenticatedCaller::for_lxapp(&app);
            let dispatched = get_host_for_caller("ext_privilege.scan", &caller).is_some();
            let listed = effective_route_inventory(&caller).contains_key("ext_privilege.scan");
            assert_eq!(dispatched, listed, "dispatch and the Ready schema agree");
            dispatched
        };
        assert!(reaches(None), "no registry grant: default allow");
        assert!(reaches(Some(LxAppPermissions::network([
            "api.example.com"
        ]))));
        assert!(reaches(Some(LxAppPermissions::privileges([
            "com.test.scanner"
        ]))));
        assert!(reaches(Some(LxAppPermissions::privileges(["*"]))));
        assert!(!reaches(Some(LxAppPermissions::privileges(["downloads"]))));
        assert!(!reaches(Some(LxAppPermissions::privileges(
            Vec::<String>::new()
        ))));

        let (_root, app) = standard_session(None);
        let caller = AuthenticatedCaller::for_lxapp(&app);
        app.set_status(LxAppSessionStatus::Closed);
        assert!(
            get_host_for_caller("ext_privilege.scan", &caller).is_none(),
            "a closed session holds no privilege"
        );
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn a_home_that_never_opened_grants_only_while_native_code_has_a_plugin_page_open() {
        let grants = |home: bool| {
            let (root, app) = session_with(true, |app| app.is_home_lxapp = home);
            app.set_status(LxAppSessionStatus::Closed);
            app.logic_context.store(7, Ordering::SeqCst);
            let scope = AppScope::from_lxapp(&app);
            (root, app, move || {
                scope.resource_grants().live_owner().is_ok()
            })
        };
        let (_root, app, granted) = grants(true);
        assert!(!granted(), "no page");
        let (flow, _ended) = app
            .begin_native_plugin_flow("com.test.account", true)
            .unwrap();
        assert!(granted());
        for status in [LxAppSessionStatus::Closing, LxAppSessionStatus::Restarting] {
            app.set_status(status);
            assert!(!granted(), "{status:?}");
        }
        app.set_status(LxAppSessionStatus::Closed);
        app.logic_context.store(0, Ordering::SeqCst);
        assert!(!granted(), "its Logic ended");
        app.logic_context.store(7, Ordering::SeqCst);
        assert!(granted());
        let canceled = crate::lxapp::PluginFlowResult::Canceled;
        app.end_native_plugin_flow("com.test.account", flow, canceled);
        assert!(!granted(), "the page closed");

        let (_root, guest, granted) = grants(false);
        let _flow = guest
            .begin_native_plugin_flow("com.test.account", true)
            .unwrap();
        assert!(!granted(), "only home");
    }

    /// The caller, a removed page and an ending Logic may each close a Logic channel.
    #[tokio::test]
    async fn a_logic_channel_closes_once_and_takes_nothing_after() {
        let (mut route, caller, _outbound) =
            ChannelContext::<JsonValue, JsonValue>::for_logic("once".into());
        let page = caller.clone();
        caller.send_data("1".into());
        caller.send_close(Some(lingxia_error::Error::aborted("mine")));
        page.send_close(Some(lingxia_error::Error::internal("too late")));
        page.send_data("2".into());

        assert!(matches!(
            route.recv_raw().await,
            Some(RawChannelInbound::Data(json)) if json == "1"
        ));
        match route.recv_raw().await {
            Some(RawChannelInbound::Close { error }) => {
                assert_eq!(error.unwrap().code(), "E_ABORT");
            }
            _ => panic!("the first close did not arrive"),
        }
        assert!(route.inbound_rx.try_recv().is_err(), "nothing follows it");

        let mut ended = std::pin::pin!(page.route_ended());
        assert!(
            futures::poll!(ended.as_mut()).is_pending(),
            "the route still holds the channel"
        );
        drop(route);
        ended.await;
    }

    #[test]
    fn a_granted_extension_route_needs_a_grant_naming_it() {
        use crate::provider::LxAppPermissions;
        register_host_entry(
            HostRegistrationEntry::Handler(HostRegistration::new(
                "ext_granted",
                "pay",
                RouteAudience::AppSessionOnly,
                Arc::new(TestHostHandler),
            ))
            .in_extension("com.test.pay", ExtensionAccess::Granted),
        );
        let reaches_session = |(_root, app): (tempfile::TempDir, Arc<LxApp>)| {
            let caller = AuthenticatedCaller::for_lxapp(&app);
            let dispatched = get_host_for_caller("ext_granted.pay", &caller).is_some();
            let listed = effective_route_inventory(&caller).contains_key("ext_granted.pay");
            assert_eq!(dispatched, listed, "dispatch and the Ready schema agree");
            dispatched
        };
        let reaches = |permissions| reaches_session(standard_session(Some(permissions)));
        let home = || session_with(true, |app| app.approve_unrestricted_permissions_for_test());
        assert!(reaches_session(home()), "home holds every class");
        let guest = || session_with(true, |app| app.start_guest_permissions_for_test());
        assert!(
            !reaches_session(guest()),
            "a guest the registry gave no grant does not hold it"
        );
        assert!(
            !reaches(LxAppPermissions::network(["api.example.com"])),
            "a grant that leaves privileges open does not name it"
        );
        assert!(reaches(LxAppPermissions::privileges(["com.test.pay"])));
        assert!(reaches(LxAppPermissions::privileges(["*"])));
        assert!(!reaches(LxAppPermissions::privileges(["downloads"])));
    }

    #[test]
    fn a_host_named_extension_route_admits_only_the_apps_the_host_names() {
        use crate::provider::LxAppPermissions;
        const ID: &str = "com.test.run";
        let policy = EffectiveRoutePolicy::new(RouteAudience::AppSessionOnly)
            .in_extension(ID, ExtensionAccess::Host);
        let reaches = |app: &Arc<LxApp>| authorize(&AuthenticatedCaller::for_lxapp(app), policy);

        let (_root, home) =
            session_with(true, |app| app.approve_unrestricted_permissions_for_test());
        assert!(!reaches(&home), "not even home");
        let (_root, granted) = standard_session(Some(LxAppPermissions::privileges([ID, "*"])));
        assert!(!reaches(&granted), "a registry grant does not name it");
        assert_eq!(
            extension_refusal(&AuthenticatedCaller::for_lxapp(&granted), policy),
            Some((ID, ExtensionRefusal::Unprivileged(ExtensionAccess::Host)))
        );

        extension::name_extension_apps("com.test.other", &[&granted.appid]);
        assert!(!reaches(&granted), "named for another extension");
        extension::name_extension_apps(ID, &[&granted.appid]);
        assert!(reaches(&granted));
        assert!(!reaches(&home), "naming one app names no other");

        granted.set_status(LxAppSessionStatus::Closed);
        assert!(!reaches(&granted), "a closed session holds nothing");

        // Being named does not declare it.
        let (_root, undeclared) = session_declaring(None, false);
        extension::name_extension_apps(ID, &[&undeclared.appid]);
        assert!(!reaches(&undeclared));
    }

    #[test]
    fn an_extension_route_needs_the_caller_to_declare_it_even_when_synthetic() {
        register_host_entry(
            HostRegistrationEntry::Handler(HostRegistration::new(
                "ext_declared",
                "scan",
                RouteAudience::AppSessionOnly,
                Arc::new(TestHostHandler),
            ))
            .in_extension("com.test.declared", ExtensionAccess::Default),
        );
        let reaches = |declares_all: bool| {
            let (_root, app) = session_declaring(None, declares_all);
            let caller = AuthenticatedCaller::for_lxapp(&app);
            let dispatched = get_host_for_caller("ext_declared.scan", &caller).is_some();
            let listed = effective_route_inventory(&caller).contains_key("ext_declared.scan");
            assert_eq!(dispatched, listed, "dispatch and the Ready schema agree");
            dispatched
        };
        assert!(reaches(true));
        // Production registers synthetic lxapps (the built-in browser): its bundle source is no
        // declaration, and home holds every privilege class, so only the declaration refuses it.
        assert!(!reaches(false));
    }

    #[cfg(not(windows))]
    #[test]
    fn an_extension_refusal_is_told_only_to_an_admitted_open_decided_caller() {
        use crate::provider::LxAppPermissions;
        let route = |access| {
            EffectiveRoutePolicy::new(RouteAudience::AppSessionOnly)
                .in_extension("com.test.why", access)
        };
        let refusal = |permissions: Option<LxAppPermissions>,
                       declares_all: bool,
                       policy: EffectiveRoutePolicy| {
            let (_root, app) = session_declaring(permissions, declares_all);
            let caller = AuthenticatedCaller::for_lxapp(&app);
            let refusal = extension_refusal(&caller, policy);
            assert!(refusal.is_none() || !authorize(&caller, policy));
            refusal.map(|(id, why)| {
                assert_eq!(id, "com.test.why");
                why
            })
        };
        let default = route(ExtensionAccess::Default);
        let granted = route(ExtensionAccess::Granted);
        let downloads = || Some(LxAppPermissions::privileges(["downloads"]));

        assert_eq!(refusal(None, true, default), None, "admitted");
        assert_eq!(
            refusal(None, false, default),
            Some(ExtensionRefusal::Undeclared)
        );
        assert_eq!(
            refusal(downloads(), true, default),
            Some(ExtensionRefusal::Unprivileged(ExtensionAccess::Default))
        );
        assert_eq!(
            refusal(
                Some(LxAppPermissions::network(["api.example.com"])),
                true,
                granted
            ),
            Some(ExtensionRefusal::Unprivileged(ExtensionAccess::Granted))
        );
        let control_only = EffectiveRoutePolicy::new(RouteAudience::ControlAppOnly)
            .in_extension("com.test.why", ExtensionAccess::Default);
        assert_eq!(refusal(downloads(), true, control_only), None, "audience");

        let (_root, closed) = session_declaring(downloads(), true);
        closed.set_status(LxAppSessionStatus::Closed);
        let caller = AuthenticatedCaller::for_lxapp(&closed);
        assert_eq!(extension_refusal(&caller, default), None, "closed");

        let mut deferred = None;
        let (_root, pending) = session_with(true, |app| {
            deferred = Some(app.defer_permissions_for_test());
        });
        let caller = AuthenticatedCaller::for_lxapp(&pending);
        assert!(!authorize(&caller, default));
        assert_eq!(extension_refusal(&caller, default), None, "pending");
        deferred
            .unwrap()
            .resolve(Some(LxAppPermissions::privileges(["downloads"])));
        assert_eq!(
            extension_refusal(&caller, default),
            Some((
                "com.test.why",
                ExtensionRefusal::Unprivileged(ExtensionAccess::Default)
            ))
        );
    }

    #[test]
    fn audience_matrix_uses_authenticated_caller_class() {
        let standard = AuthenticatedCaller::standard_for_test(1);
        let control = AuthenticatedCaller::control_for_test(1);
        let surface = AuthenticatedCaller::surface_for_test(1);

        let audiences = [
            RouteAudience::AppSessionOnly,
            RouteAudience::ControlAppOnly,
            RouteAudience::ControlSurfaceOnly,
            RouteAudience::ControlAppOrSurface,
        ];
        assert_eq!(
            audiences.map(|audience| authorize(&standard, EffectiveRoutePolicy::new(audience))),
            [true, false, false, false]
        );
        assert_eq!(
            audiences.map(|audience| authorize(&control, EffectiveRoutePolicy::new(audience))),
            [true, true, false, true]
        );
        assert_eq!(
            audiences.map(|audience| authorize(&surface, EffectiveRoutePolicy::new(audience))),
            [true, false, true, true]
        );
    }

    #[test]
    fn same_app_id_schema_and_all_dispatch_families_use_authenticated_caller_class() {
        let callers = [
            AppSessionClass::StandardApp,
            AppSessionClass::ControlApp,
            AppSessionClass::ControlSurface,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, class)| AuthenticatedCaller {
            source: AuthenticatedCallerSource::LxAppSession {
                class,
                scope: AppScope::for_test("same.app", 42 + index as u64),
            },
        })
        .collect::<Vec<_>>();
        let audiences = [
            RouteAudience::AppSessionOnly,
            RouteAudience::ControlAppOnly,
            RouteAudience::ControlSurfaceOnly,
            RouteAudience::ControlAppOrSurface,
        ];
        let mut registry = EffectiveRouteRegistry::new();
        for (index, audience) in audiences.into_iter().enumerate() {
            for kind in [
                HostRouteKind::Call,
                HostRouteKind::Stream,
                HostRouteKind::Channel,
            ] {
                let family = match kind {
                    HostRouteKind::Call => "call",
                    HostRouteKind::Stream => "stream",
                    HostRouteKind::Channel => "channel",
                };
                let handler = match kind {
                    HostRouteKind::Call | HostRouteKind::Stream => {
                        RouteHandler::Host(Arc::new(TestHostHandler))
                    }
                    HostRouteKind::Channel => RouteHandler::Channel(Arc::new(TestChannelHandler)),
                };
                assert!(registry.try_register(
                    format!("test.{family}{index}"),
                    EffectiveRouteRecord {
                        metadata: EffectiveRouteMetadata {
                            kind,
                            policy: EffectiveRoutePolicy::new(audience),
                        },
                        handler,
                    },
                ));
            }
        }

        for caller in &callers {
            let schema = registry.schema_for_caller(caller);
            for (index, audience) in audiences.iter().copied().enumerate() {
                let expected = authorize(caller, EffectiveRoutePolicy::new(audience));
                let call = format!("test.call{index}");
                let stream = format!("test.stream{index}");
                let channel = format!("test.channel{index}");
                assert_eq!(
                    schema.methods.get(&call).copied(),
                    expected.then_some("call"),
                    "unary schema diverged for {call}",
                );
                assert_eq!(
                    schema.methods.get(&stream).copied(),
                    expected.then_some("stream"),
                    "stream schema diverged for {stream}",
                );
                assert_eq!(
                    schema.channels.contains(&channel),
                    expected,
                    "channel schema diverged for {channel}",
                );
                assert_eq!(
                    registry.host_for_caller(&call, caller).is_some(),
                    expected,
                    "request dispatch diverged for {call}",
                );
                assert_eq!(
                    registry.host_for_caller(&call, caller).is_some(),
                    expected,
                    "notification dispatch diverged for {call}",
                );
                assert_eq!(
                    registry.host_for_caller(&stream, caller).is_some(),
                    expected,
                    "stream dispatch diverged for {stream}",
                );
                assert_eq!(
                    registry.channel_for_caller(&channel, caller).is_some(),
                    expected,
                    "channel-open dispatch diverged for {channel}",
                );
            }
        }
    }
}
