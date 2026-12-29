//! Where a tap goes.
//!
//! A product registers its internal locations once at startup and then names
//! them from anywhere — a notification, a menu item, the tray — instead of
//! spelling out an HTTPS URL for something that never leaves the device.
//!
//! ```no_run
//! use lingxia::navigation::{NavigationRoute, NavigationRoutes, RouteParam};
//!
//! fn routes(routes: &mut NavigationRoutes) -> Result<(), String> {
//!     routes.add(
//!         NavigationRoute::new("downloads.detail", |request| {
//!             let id = request.param_str("downloadId").unwrap_or_default();
//!             open_download_window(id);
//!             Ok(())
//!         })
//!         .param(RouteParam::string("downloadId")),
//!     )
//! }
//! # fn open_download_window(_id: &str) {}
//! ```
//!
//! Handlers navigate and nothing else. A side effect the user has to approve
//! belongs behind the screen the handler opens, not in the handler.
//!
//! This is not the lxapp-facing page router. `lx.nav` moves between pages of
//! the lxapp that called it, and `lx.nav.go({ app })` moves between lxapps — both are in-process calls from a live lxapp. A target
//! here comes from outside the product (an OS notification tap, a menu, the
//! tray) and has to survive the process exiting. `{ kind: 'page' }` and
//! `{ kind: 'app' }` use the same page-name + query contract as those APIs
//! and need no host registration. `{ kind: 'route' }` names what the host
//! registered: a location that is not a page. [`lxapp_page_route`] is the
//! host-side helper when a product still wants a named, schema-checked
//! route that happens to open a page.

use lingxia_service::navigation as service;

pub use lingxia_service::navigation::{
    NavigationError, NavigationRequest, NavigationRoute, NavigationRoutes, NavigationSource,
    NavigationTarget, RouteParam, RouteParamKind, install_activate_handler,
};

/// Open a target from a product entry point such as a menu or the tray.
///
/// Validates against the sealed route registry (or the App Link host
/// allowlist) and waits for the runtime when it is still starting.
pub fn open(target: NavigationTarget, source: NavigationSource) -> crate::Result<()> {
    service::dispatch(NavigationRequest::new(target, source))
        .map_err(|error| crate::Error::invalid_arg(error.to_string()))
}

/// A route that opens one page of one lxapp.
///
/// The lxapp and the page are fixed here, at registration: a caller names the
/// route, never a path. `page` is the configured page name from `lxapp.json`,
/// resolved the same way `lx.nav.go({ app })` resolves it — internal paths are
/// not a public selector anywhere else, and a navigation target is no place to
/// reintroduce them.
///
/// Schema-checked parameters become the page query, so the page reads them
/// exactly as it reads any other launch query. App `onOpen` hears it
/// without a `link`: an internal route is not an App Link.
///
/// ```no_run
/// use lingxia::navigation::{NavigationRoutes, RouteParam, lxapp_page_route};
///
/// fn routes(routes: &mut NavigationRoutes) -> Result<(), String> {
///     routes.add(
///         lxapp_page_route("orders.detail", "com.example.shop", "order")
///             .param(RouteParam::string("orderId")),
///     )
/// }
/// ```
pub fn lxapp_page_route(
    name: impl Into<String>,
    appid: impl Into<String>,
    page: impl Into<String>,
) -> NavigationRoute {
    let appid = appid.into();
    let page = page.into();
    NavigationRoute::new(name, move |request| {
        let params = match &request.target {
            NavigationTarget::Route { params, .. } => serde_json::Value::Object(params.clone()),
            _ => serde_json::Value::Object(Default::default()),
        };
        let appid = appid.clone();
        let page = page.clone();
        spawn_open_lxapp_page(appid, Some(page), params).map_err(NavigationError::unavailable)
    })
}

fn spawn_open_lxapp_page(
    appid: String,
    page: Option<String>,
    query: serde_json::Value,
) -> Result<(), String> {
    let options = lxapp::LxAppStartupOptions::for_page(page.as_deref(), Some(&query))?
        .set_release_type(lxapp::resolve_open_channel(&appid, None));
    open_or_say(appid, options);
    Ok(())
}

/// Open what a person pressed outside the lxapps, a link or a notification, and tell them when
/// it does not open.
pub(crate) fn open_or_say(appid: String, options: lxapp::LxAppStartupOptions) {
    // Taken before the host asks for home, which waits for it.
    let reservation = crate::bootstrap::external_open();
    std::mem::drop(crate::task::spawn(async move {
        let result: crate::Result<()> = async {
            lxapp::ensure_ordinary_app_target(&appid)?;
            let prepare = lxapp::prepare_lxapp_open(&appid, options.release_type);
            reservation.prepare(prepare).await?;
            if !lxapp::reopen_in_place(&appid, &options).await? {
                // Keep the executor free while Logic decides the first page.
                let target = appid.clone();
                crate::task::spawn_blocking(move || lxapp::open_lxapp(&target, options)).await??;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            reservation.failed().await;
            if !lxapp::notify_lxapp_open_blocked(&error) {
                say_unavailable(&appid, error);
            }
        } else {
            reservation.opened();
        }
    }));
}

fn say_unavailable(appid: &str, error: crate::Error) {
    #[cfg(feature = "standard")]
    {
        use lingxia_error::code;
        let word = match (error.code(), error.reason()) {
            (_, Some("appNotInstalled")) => "appNotInstalled",
            (code::NOT_FOUND, _) => "notFound",
            (code::NETWORK, _) => "network",
            (code::TIMEOUT, _) => "timeout",
            _ => "",
        };
        if let Some(message) = lingxia_logic::view_error_word(word, &lxapp::display_language()) {
            log::warn!("could not open {appid}: {error}");
            return show_unavailable(message.to_string());
        }
    }
    service::report_unavailable(&NavigationError::unavailable(format!(
        "could not open {appid}: {error}"
    )));
}

fn validate_lxapp_page(appid: &str, page: Option<&str>) -> Result<(), NavigationError> {
    let unavailable =
        |error| NavigationError::invalid(format!("lxapp {appid} is not available: {error}"));
    lxapp::ensure_ordinary_app_target(appid).map_err(unavailable)?;
    let release_type = lxapp::resolve_open_channel(appid, None);
    let target = lxapp::ensure_lxapp(appid, release_type).map_err(unavailable)?;
    if let Some(page) = page.filter(|page| !page.is_empty())
        && target.find_page_path_by_name(page).is_none()
    {
        return Err(NavigationError::invalid(format!(
            "page name is not configured: {page}"
        )));
    }
    Ok(())
}

/// Check a target without opening it. Same rules the dispatcher applies.
pub fn validate(target: &NavigationTarget) -> crate::Result<()> {
    service::validate(target).map_err(|error| crate::Error::invalid_arg(error.to_string()))
}

/// The route names this build registered, sorted. For diagnostics.
pub fn route_names() -> Vec<String> {
    service::route_names()
}

/// Open what an OS notification tap was carrying.
///
/// Platform SDK entry points call this with the token the OS handed back.
/// Returns `1` when a target was dispatched, `0` when the token no longer
/// resolves — the product still comes forward and says why.
pub fn activate_notification(token: &str) -> i32 {
    service::activate_notification(token)
}

/// Collect host routes, seal the registry, and point the intent store at the
/// product's private state directory.
pub(crate) fn install(state_dir: std::path::PathBuf) -> crate::Result<()> {
    service::install_lxapp_page_handlers(validate_lxapp_page, |appid, page, query| {
        spawn_open_lxapp_page(
            appid.to_string(),
            page.map(str::to_string),
            serde_json::Value::Object(query.clone()),
        )
        .map_err(NavigationError::unavailable)
    });
    service::intent::init(state_dir);
    service::intent::recover();
    let mut routes = NavigationRoutes::new();
    crate::host_addon::run_install_navigation_routes(&mut routes)
        .map_err(|error| crate::Error::internal(format!("navigation route: {error}")))?;
    let count = routes.len();
    service::install(routes).map_err(crate::Error::internal)?;
    log::info!("navigation registry sealed with {count} route(s)");
    service::drain_deferred_activations();
    Ok(())
}

/// The runtime can open targets now. Drains whatever a cold-start tap queued.
pub(crate) fn mark_ready() {
    service::mark_ready();
}

/// Say when a target cannot be opened, and bring a desktop product forward for a tap: one that
/// resolves to nothing still lands on a visible product.
pub(crate) fn install_handlers() {
    service::install_feedback_handler(|_| show_unavailable(unavailable_message()));
    #[cfg(all(feature = "standard", not(windows)))]
    lxapp::set_lxapp_open_blocked_listener(Box::new(show_lxapp_unavailable));
    #[cfg(target_os = "macos")]
    service::install_activate_handler(lingxia_platform::bring_app_forward);
}

#[cfg(all(feature = "standard", not(windows)))]
fn show_lxapp_unavailable(status: lxapp::LxAppStatus) {
    use lingxia_logic::I18nKey;
    use lxapp::feedback::FeedbackDialog;
    let key = match status {
        lxapp::LxAppStatus::Maintain => I18nKey::LxappUnavailableMaintain,
        lxapp::LxAppStatus::Suspended => I18nKey::LxappUnavailableSuspended,
        _ => return,
    };
    let Some(layer) = lxapp::feedback::feedback_layer() else {
        return;
    };
    let language = lxapp::display_language();
    let alert = FeedbackDialog::Alert {
        title: I18nKey::LxappUnavailableTitle.get(&language).to_string(),
        message: key.get(&language).to_string(),
        confirm: None,
        destructive: false,
    };
    if let Err(error) = layer.dialog("", &language, alert) {
        log::warn!("lxapp unavailable notice not shown: {error}");
    }
}

fn show_unavailable(title: String) {
    use lxapp::feedback::{FeedbackPosition, FeedbackToast, FeedbackTone};
    let Some(layer) = lxapp::feedback::feedback_layer() else {
        return;
    };
    // No lxapp asked: the layer shows it over the shell's window.
    let _ = layer.toast(
        "",
        FeedbackToast {
            title,
            tone: FeedbackTone::Danger,
            loading: false,
            modal: false,
            position: FeedbackPosition::Center,
            duration: Some(std::time::Duration::from_millis(2500)),
        },
    );
}

#[cfg(feature = "standard")]
fn unavailable_message() -> String {
    lingxia_logic::I18nKey::NotificationTargetUnavailable
        .get(&lxapp::display_language())
        .to_string()
}

#[cfg(not(feature = "standard"))]
fn unavailable_message() -> String {
    "Couldn't open this.".to_string()
}

#[cfg(all(test, feature = "testing", feature = "standard"))]
mod tests {
    use super::*;
    use crate::testing::TestStore;
    use serde_json::json;
    use std::sync::OnceLock;
    use std::time::Duration;

    const HOME: &str = "com.example.link-home";
    const CHAT: &str = "com.example.link-chat";
    const RESERVED: [&str; 3] = [
        lxapp::BROWSER_SYSTEM_APP_ID,
        "app.lingxia.terminal-settings",
        lxapp::HOST_SURFACE_OWNER_APP_ID,
    ];
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    // The store skips bootstrap. Each test installs the handler it drives.
    fn store() -> &'static TestStore {
        static STORE: OnceLock<TestStore> = OnceLock::new();
        STORE.get_or_init(|| {
            let store = TestStore::__desktop(|| {});
            let config = json!({
                "productName": "Test", "productVersion": "1.0.0",
                "homeAppId": HOME, "homeAppVersion": "1.0.0",
                "appLinks": { "hostsByEnv": { "dev": ["example.com"], "prod": ["example.com"] } },
            });
            lingxia_host_config::AppConfig::parse_and_validate(&config.to_string())
                .and_then(lingxia_host_config::set_app_config)
                .unwrap();
            let dir = tempfile::tempdir().unwrap();
            for appid in RESERVED.into_iter().chain([HOME, CHAT]) {
                let manifest = json!({
                    "minRuntime": env!("CARGO_PKG_VERSION"),
                    "appId": appid, "version": "1.0.0", "logic": false,
                    "pages": [{ "name": "chat", "path": "pages/chat/index" }],
                });
                std::fs::write(dir.path().join("lxapp.json"), manifest.to_string()).unwrap();
                store.stage(dir.path()).unwrap();
            }
            store.make_live(HOME).unwrap();
            store
        })
    }

    async fn installed_without_sessions() {
        for appid in RESERVED.into_iter().chain([CHAT]) {
            store().make_live(appid).unwrap();
            lxapp::terminate_lxapp(appid).unwrap().await.unwrap();
            assert!(lxapp::try_get(appid).is_none(), "{appid} is still live");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_app_link_opens_an_lxapp_but_none_that_only_the_host_opens() {
        let _turn = TURN.lock().await;
        installed_without_sessions().await;
        crate::applink::install_handler();
        let (said, mut feedback) = tokio::sync::mpsc::unbounded_channel();
        service::install_feedback_handler(move |error| {
            let _ = said.send(error.clone());
        });
        let link = |appid: &str| {
            let url = format!("https://example.com/lxapp/{appid}");
            assert_eq!(lingxia_service::applink::deliver(&url), 1, "{url}");
        };
        for appid in RESERVED {
            link(appid);
            let answer = tokio::time::timeout(Duration::from_secs(5), feedback.recv()).await;
            let class = lxapp::try_get(appid).map(|app| app.app_session_class());
            assert_eq!(class, None, "{appid} got a session: {answer:?}");
            let Some(NavigationError::Unavailable(message)) = answer.unwrap() else {
                panic!("expected unavailable feedback for {appid}");
            };
            assert!(message.contains(appid), "{message}");
            assert!(message.contains("reserved"), "{message}");
        }
        let platform = store().platform();
        link(CHAT);
        tokio::time::timeout(Duration::from_secs(5), async {
            while !platform.calls_to("show_lxapp").iter().any(|call| {
                matches!(call, lingxia_platform::fake::Call::ShowApp { app, .. } if app == CHAT)
            }) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        lxapp::terminate_lxapp(CHAT).unwrap().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn checking_a_notification_target_refuses_reserved_ids_before_creating_a_session() {
        let _turn = TURN.lock().await;
        installed_without_sessions().await;
        let state = tempfile::tempdir().unwrap();
        install(state.path().to_path_buf()).unwrap();
        let check = |appid: &str| {
            service::validate(&NavigationTarget::App {
                appid: appid.to_string(),
                page: Some("chat".to_string()),
                query: Default::default(),
            })
        };
        for appid in RESERVED {
            let answer = check(appid);
            let class = lxapp::try_get(appid).map(|app| app.app_session_class());
            assert_eq!(class, None, "{appid} got a session: {answer:?}");
            let Err(NavigationError::InvalidTarget(message)) = answer else {
                panic!("expected an invalid target for {appid}: {answer:?}");
            };
            assert!(message.contains(appid), "{message}");
            assert!(message.contains("reserved"), "{message}");
        }
        check(CHAT).unwrap();
        lxapp::terminate_lxapp(CHAT).unwrap().await.unwrap();
    }
}
