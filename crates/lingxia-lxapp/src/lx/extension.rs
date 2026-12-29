//! Extension system for extending LxApp JavaScript contexts.
//!
//! This module provides a way for external crates to register custom functionality
//! that will be automatically available in the JavaScript environment of an LxApp.
//! This API is only available when the `js-appservice` feature is enabled.
//!
//! ## Example
//!
//! ```rust
//! use lingxia_lxapp::lx::extension::{LxLogicExtension, register_logic_extension};
//! use rong::{JSContext, JSFunc, JSResult};
//!
//! struct MyFeatureExtension;
//!
//! impl LxLogicExtension for MyFeatureExtension {
//!     fn init(&self, ctx: &JSContext) -> JSResult<()> {
//!         fn greet_from_rust(_ctx: JSContext) -> JSResult<String> {
//!             Ok("Hello from Rust Extension!".to_string())
//!         }
//!
//!         let js_greet_func = JSFunc::new(ctx, greet_from_rust)?;
//!         ctx.global().set("greetFromRust", js_greet_func)?;
//!         // Now, `greetFromRust()` will be available in the LxApp's JS logic.
//!         Ok(())
//!     }
//! }
//!
//! //  Register the extension during crate initialization
//! fn init_my_feature() {
//!     register_logic_extension(Box::new(MyFeatureExtension));
//! }
//! ```
//!

use crate::AppSessionClass;
use rong::{JSContext, JSResult};
#[cfg(feature = "js-appservice")]
use std::cell::Cell;
#[cfg(feature = "js-appservice")]
use std::sync::{Mutex, OnceLock};

/// Sealed plugin execution scope passed to [`LxLogicExtension::init_plugin_scope`].
///
/// Only the runtime constructs an `LxPluginScope`, and only for plugins declared
/// in the host `lxapp.json`, so JS cannot forge an arbitrary `plugin_id`.
#[derive(Clone)]
pub struct LxPluginScope {
    lxapp: std::sync::Arc<crate::LxApp>,
    plugin_id: String,
}

impl LxPluginScope {
    pub(crate) fn new(lxapp: std::sync::Arc<crate::LxApp>, plugin_id: String) -> Self {
        Self { lxapp, plugin_id }
    }

    pub fn lxapp(&self) -> &std::sync::Arc<crate::LxApp> {
        &self.lxapp
    }

    pub fn host_appid(&self) -> &str {
        &self.lxapp.appid
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    /// Closes when this native open fails or its page ends.
    #[cfg(feature = "js-appservice")]
    pub fn native_page_lifetime(&self) -> Option<tokio::sync::watch::Receiver<()>> {
        self.lxapp.native_plugin_page_lifetime(&self.plugin_id)
    }

    pub fn user_data_dir(&self) -> std::path::PathBuf {
        self.lxapp.plugin_user_data_dir(&self.plugin_id)
    }

    pub fn user_cache_dir(&self) -> std::path::PathBuf {
        self.lxapp.plugin_user_cache_dir(&self.plugin_id)
    }

    pub fn resolve_accessible_path(
        &self,
        path: &str,
    ) -> Result<std::path::PathBuf, lingxia_error::Error> {
        self.lxapp
            .resolve_plugin_accessible_path(&self.plugin_id, path)
    }
}

/// A trait for extensions that extend LxApp's JavaScript capabilities.
///
/// Implementors define how their functionality is integrated into the JS environment
/// by interacting with the provided [`JSContext`] in the `init` method.
pub trait LxLogicExtension: Send + Sync {
    /// Initialize the extension within the given JavaScript context.
    fn init(&self, ctx: &JSContext) -> JSResult<()>;

    /// Optionally attach plugin-scoped namespaces onto `plugin_lx` (whose prototype is
    /// the host's `lx`). Extensions that do not override this fall through to the host `lx`.
    fn init_plugin_scope(
        &self,
        _ctx: &JSContext,
        _plugin_lx: &rong::JSObject,
        _scope: &LxPluginScope,
    ) -> JSResult<()> {
        Ok(())
    }
}

/// Replaces an existing member of the reserved `Rong` namespace with a
/// wrapper built from the original. See [`register_rong_member_wrapper`].
/// Automation plumbing: only with the `automation` feature.
#[cfg(feature = "automation")]
#[doc(hidden)]
pub type RongMemberWrapper = fn(&JSContext, rong::JSValue) -> JSResult<rong::JSValue>;

/// Registered `Rong` member wrappers, applied to each Logic context.
#[cfg(feature = "automation")]
struct RongMemberWrappers(std::sync::Mutex<Vec<(&'static str, RongMemberWrapper)>>);

#[cfg(feature = "automation")]
impl RongMemberWrappers {
    const fn new() -> Self {
        Self(std::sync::Mutex::new(Vec::new()))
    }

    fn list(&self) -> std::sync::MutexGuard<'_, Vec<(&'static str, RongMemberWrapper)>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[cfg_attr(not(feature = "js-appservice"), allow(dead_code))]
    fn register(&self, member: &'static str, wrap: RongMemberWrapper) {
        let mut wrappers = self.list();
        if !wrappers
            .iter()
            .any(|(name, known)| *name == member && std::ptr::fn_addr_eq(*known, wrap))
        {
            wrappers.push((member, wrap));
        }
    }

    fn apply(&self, ctx: &JSContext) -> Vec<(&'static str, String)> {
        let wrappers = self.list().clone();
        let mut failures = Vec::new();
        if wrappers.is_empty() {
            return failures;
        }
        let Some(namespace) = ctx
            .global()
            .get::<_, rong::JSValue>("Rong")
            .ok()
            .and_then(|value| value.into_object())
        else {
            return failures;
        };
        for (member, wrap) in wrappers {
            if !namespace.has_property(member).unwrap_or(false) {
                continue;
            }
            let result = namespace
                .get::<_, rong::JSValue>(member)
                .and_then(|original| {
                    if original.is_undefined() {
                        return Ok(());
                    }
                    let wrapped = wrap(ctx, original)?;
                    namespace.set(member, wrapped).map(|_| ())
                });
            if let Err(err) = result {
                failures.push((member, err.to_string()));
            }
        }
        failures
    }
}

#[cfg(feature = "automation")]
static RONG_MEMBER_WRAPPERS: RongMemberWrappers = RongMemberWrappers::new();

/// Wrap an existing `Rong` member (`Rong.SSE`) in every Logic context, for
/// the automation runtime's test network routing. Extensions run after
/// `Rong` is frozen and cannot touch it; a wrapper runs just before, and can
/// only replace a member that already exists — never add one — so the
/// namespace stays reserved. Call at process bootstrap; registering the
/// same wrapper for the same member again is a no-op, so a member is never
/// wrapped twice by it.
///
/// Automation plumbing, not an app API: it exists only with the
/// `automation` feature, which product builds leave off, so there `Rong`
/// is sealed exactly as the runtime created it.
#[cfg(all(feature = "js-appservice", feature = "automation"))]
#[doc(hidden)]
pub fn register_rong_member_wrapper(member: &'static str, wrap: RongMemberWrapper) {
    RONG_MEMBER_WRAPPERS.register(member, wrap);
}

/// Apply the registered wrappers to `ctx`'s `Rong`, before it is frozen.
/// A member the context does not have is left absent.
#[cfg(feature = "automation")]
pub(crate) fn apply_rong_member_wrappers(ctx: &JSContext) -> Vec<(&'static str, String)> {
    RONG_MEMBER_WRAPPERS.apply(ctx)
}

/// Without the `automation` feature nothing can be registered.
#[cfg(not(feature = "automation"))]
pub(crate) fn apply_rong_member_wrappers(_ctx: &JSContext) -> Vec<(&'static str, String)> {
    Vec::new()
}

// Type alias for convenience when handling boxed extensions.
type BoxedExtension = Box<dyn LxLogicExtension>;

#[derive(Clone, Copy)]
enum ExtensionAudience {
    StandardOnly,
    HostAssigned,
}

struct RegisteredExtension {
    extension: BoxedExtension,
    audience: ExtensionAudience,
}

fn audience_allows(audience: ExtensionAudience, class: AppSessionClass) -> bool {
    matches!(audience, ExtensionAudience::HostAssigned) || class == AppSessionClass::StandardApp
}

// Global registry for LxApp extensions. Initialized only once.
#[cfg(feature = "js-appservice")]
static EXTENSIONS: OnceLock<Mutex<Vec<RegisteredExtension>>> = OnceLock::new();

#[cfg(feature = "js-appservice")]
thread_local! {
    static HOST_REGISTRATION_PHASE: Cell<bool> = const { Cell::new(false) };
}

/// Registers an extension to be initialized for LxApp JavaScript contexts.
///
/// This function should be called during the initialization phase of crates
/// that wish to extend LxApp functionality. The order of registration determines
/// the order of initialization.
///
/// # Arguments
///
/// * `extension`: A boxed instance of a type implementing [`LxLogicExtension`].
///
/// # Panics
///
/// Panics if called after the extension registry has been read for the first time
/// (i.e., after LxApp context creation has started). This is to prevent
/// modifications during runtime which could lead to inconsistencies.
#[cfg(feature = "js-appservice")]
pub fn register_logic_extension(extension: BoxedExtension) {
    let audience = HOST_REGISTRATION_PHASE.with(|phase| {
        if phase.get() {
            ExtensionAudience::HostAssigned
        } else {
            ExtensionAudience::StandardOnly
        }
    });
    register(extension, audience);
}

#[cfg(feature = "js-appservice")]
fn register(extension: BoxedExtension, audience: ExtensionAudience) {
    // Get or initialize the Mutex<Vec>. `OnceLock::get_or_init` ensures
    // this happens only once and is thread-safe.
    let extensions_mutex = EXTENSIONS.get_or_init(|| Mutex::new(Vec::new()));

    // Acquire the lock to access the Vec. Panics if the mutex is poisoned,
    // which typically indicates a panic occurred in another thread while
    // holding the lock.
    let mut extensions = extensions_mutex
        .lock()
        .expect("Extension registry mutex is poisoned");

    // Add the new extension to the list. This is where the actual registration happens.
    extensions.push(RegisteredExtension {
        extension,
        audience,
    });
}

#[cfg(feature = "js-appservice")]
#[unsafe(export_name = "lingxia_lxapp_register_framework_logic_extension_v1")]
pub(crate) extern "Rust" fn register_framework_logic_extension(extension: BoxedExtension) {
    register(extension, ExtensionAudience::HostAssigned);
}

#[cfg(feature = "js-appservice")]
#[unsafe(export_name = "lingxia_lxapp_run_host_extension_registration_v1")]
pub(crate) extern "Rust" fn run_host_extension_registration(action: Box<dyn FnOnce()>) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            HOST_REGISTRATION_PHASE.with(|phase| phase.set(false));
        }
    }

    HOST_REGISTRATION_PHASE.with(|phase| {
        assert!(!phase.replace(true), "nested host extension registration");
    });
    let _reset = Reset;
    action();
}

/// Executes a closure with access to the list of registered extensions.
///
/// This function acquires a lock on the global extension registry and passes
/// a reference to the `Vec<BoxedExtension>` to the provided closure `f`.
/// This is the safe way to iterate over or inspect the registered extensions
/// without needing to clone the list or the trait objects.
///
/// If no extensions have been registered, the closure `f` is not called and
/// `None` is returned.
///
/// # Arguments
///
/// * `f`: A closure that takes `&Vec<BoxedExtension>` and returns a value of type `R`.
///
/// # Returns
///
/// * `Some(R)` if extensions were registered and the closure was executed.
/// * `None` if no extensions were registered.
#[cfg(feature = "js-appservice")]
pub(crate) fn with_registered_extensions<F, R>(class: AppSessionClass, f: F) -> Option<R>
where
    F: FnOnce(Vec<&dyn LxLogicExtension>) -> R,
{
    EXTENSIONS.get().map(|extensions_mutex| {
        let extensions = extensions_mutex
            .lock()
            .expect("Extension registry mutex is poisoned");
        let selected = extensions
            .iter()
            .filter(|registered| audience_allows(registered.audience, class))
            .map(|registered| registered.extension.as_ref())
            .collect();
        f(selected)
    })
}

#[cfg(not(feature = "js-appservice"))]
pub(crate) fn with_registered_extensions<F, R>(_class: AppSessionClass, _f: F) -> Option<R>
where
    F: FnOnce(Vec<&dyn LxLogicExtension>) -> R,
{
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "automation")]
    #[tokio::test(flavor = "current_thread")]
    async fn rong_member_wrappers_replace_existing_members_only() {
        use rong::{JSEngine, JSObject, RongJS, Source};
        fn wrap(ctx: &JSContext, original: rong::JSValue) -> JSResult<rong::JSValue> {
            let wrapped = JSObject::new(ctx);
            wrapped.set("original", original)?;
            Ok(wrapped.into_js_value())
        }
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.Rong = { Existing: function Existing() {} };",
        ))
        .unwrap();
        // A registry of its own: the process one is shared with other tests.
        let wrappers = RongMemberWrappers::new();
        // Registering the same wrapper twice must not wrap the member twice.
        wrappers.register("Existing", wrap);
        wrappers.register("Existing", wrap);
        wrappers.register("Missing", wrap);
        assert_eq!(wrappers.list().len(), 2);
        let failures = wrappers.apply(&ctx);
        assert!(failures.is_empty(), "{failures:?}");
        let shape: String = ctx
            .eval(Source::from_bytes(
                "JSON.stringify([typeof Rong.Existing.original, 'Missing' in Rong])",
            ))
            .unwrap();
        assert_eq!(shape, r#"["function",false]"#);
    }

    /// Without the `automation` feature there is nothing to register, and
    /// `Rong` reaches the seal untouched.
    #[cfg(not(feature = "automation"))]
    #[tokio::test(flavor = "current_thread")]
    async fn without_automation_rong_is_never_wrapped() {
        use rong::{JSEngine, RongJS, Source};
        let runtime = RongJS::runtime();
        let ctx = runtime.context();
        ctx.eval::<()>(Source::from_bytes(
            "globalThis.Rong = { SSE: function SSE() {} }; globalThis.__before = Rong.SSE;",
        ))
        .unwrap();
        assert!(apply_rong_member_wrappers(&ctx).is_empty());
        let same: bool = ctx
            .eval(Source::from_bytes("Rong.SSE === __before"))
            .unwrap();
        assert!(same);
    }

    #[test]
    fn ordinary_extensions_cannot_enter_control_contexts() {
        assert!(audience_allows(
            ExtensionAudience::StandardOnly,
            AppSessionClass::StandardApp
        ));
        assert!(!audience_allows(
            ExtensionAudience::StandardOnly,
            AppSessionClass::ControlApp
        ));
        assert!(audience_allows(
            ExtensionAudience::HostAssigned,
            AppSessionClass::ControlApp
        ));
        assert!(!audience_allows(
            ExtensionAudience::StandardOnly,
            AppSessionClass::ControlSurface
        ));
        assert!(audience_allows(
            ExtensionAudience::HostAssigned,
            AppSessionClass::ControlSurface
        ));
    }
}
