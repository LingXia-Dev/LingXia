//! Top-level LxApp runtime operations (open/close/query/page-instance wrappers).

use super::*;

pub fn ensure_lxapp(
    appid: &str,
    release_type: Channel,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
    manager.ensure_lxapp(appid.to_string(), release_type)
}

/// Prepare a channel replacement, including release of the old Logic worker.
pub async fn ensure_lxapp_ready(
    appid: &str,
    channel: Channel,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    ensure_version_ready(appid, channel, None).await
}

#[doc(hidden)]
pub async fn ensure_version_ready(
    appid: &str,
    channel: Channel,
    target: Option<&str>,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
    manager.prepare_channel_switch(appid, channel).await?;
    manager.ensure_version(appid.to_string(), channel, target)
}

/// Native-host bootstrap for the sealed home ControlApp. Any other app id is
/// refused, so a payload id can never select this class.
#[doc(hidden)]
pub fn ensure_control_lxapp(
    authority: &crate::NativeControlPlaneAuthority,
    appid: &str,
    release_type: Channel,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    if !authority.validate() {
        return Err(lingxia_error::Error::not_supported(
            "control app bootstrap requires the live native host authority",
        ));
    }
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
    manager.ensure_lxapp_for_native_control(appid.to_string(), release_type)
}

/// Native-host bootstrap for a host-bundled control surface (Terminal
/// Settings). The id must be a bundle the host ships itself and not home.
#[doc(hidden)]
pub fn ensure_control_surface_lxapp(
    authority: &crate::NativeControlPlaneAuthority,
    appid: &str,
    release_type: Channel,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    if !authority.validate() {
        return Err(lingxia_error::Error::not_supported(
            "control surface bootstrap requires the live native host authority",
        ));
    }
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
    manager.ensure_lxapp_for_control_surface(appid.to_string(), release_type)
}

pub fn ensure_builtin_lxapp(appid: &str) -> Result<Arc<LxApp>, lingxia_error::Error> {
    refuse_registered_owner(appid)?;
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
    manager.with_builtin_lxapp(appid, std::convert::identity)
}

/// Ensure the SDK's content-less desktop surface owner exists. It provides a
/// runtime/session identity for the shared surface graph and managed providers;
/// it is not a product lxapp and never opens a page or Logic worker.
pub fn ensure_host_surface_owner() -> Result<Arc<LxApp>, lingxia_error::Error> {
    register_synthetic_lxapp(HOST_SURFACE_OWNER_APP_ID);
    ensure_builtin_lxapp(HOST_SURFACE_OWNER_APP_ID)
}

/// Open `appid` in `region`. A main comes to the front; an aside joins the
/// side panel at `edge` (the panel's current edge when `None`), registered
/// through `shell`, the app whose surface graph the window shows; only an
/// aside needs it.
pub fn open_lxapp_in_region(
    shell: Option<&LxApp>,
    appid: &str,
    region: LxAppOpenRegion,
    edge: Option<&str>,
    mut options: LxAppStartupOptions,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    match region {
        LxAppOpenRegion::Main => {
            let shown =
                super::runtime_registry::try_get(appid).is_some_and(|app| app.is_active_main());
            let app = open_lxapp(appid, options)?;
            app.activate_main_as(!shown);
            Ok(app)
        }
        LxAppOpenRegion::Aside => {
            let shell = shell.ok_or_else(|| {
                lingxia_error::Error::not_supported(format!(
                    "opening {appid} as an aside needs the window's shell lxapp"
                ))
            })?;
            options.open_mode = lingxia_platform::traits::app_runtime::LxAppOpenMode::Panel;
            options.panel_id = appid.to_string();
            let app = open_lxapp(appid, options)?;
            shell.register_host_aside(appid, edge.unwrap_or_else(|| shell.side_panel_edge()));
            Ok(app)
        }
        LxAppOpenRegion::Sheet => {
            options.open_mode = lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet;
            if options.sheet.is_none() {
                options.sheet = Some(Default::default());
            }
            open_lxapp(appid, options)
        }
    }
}

/// Bring the already-open `appid` into view in `region`, the region it
/// holds. An aside the host cannot show again (no managed shell surface, as
/// on mobile) is opened again.
pub async fn show_lxapp_in_region(
    shell: Option<&LxApp>,
    appid: &str,
    region: LxAppOpenRegion,
    edge: Option<&str>,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    refuse_registered_owner(appid)?;
    let app = super::runtime_registry::try_get(appid)
        .ok_or_else(|| lingxia_error::Error::not_found(format!("lxapp is not active: {appid}")))?;
    match region {
        // A handheld host has no switcher to activate: the main comes back by
        // re-entering, as a link does, or it stays covered and never presents.
        LxAppOpenRegion::Main if app.platform.capabilities().desktop.is_none() => {
            app.open(LxAppStartupOptions::new(""))?;
            Ok(app)
        }
        LxAppOpenRegion::Main => {
            app.activate_main();
            Ok(app)
        }
        LxAppOpenRegion::Aside => {
            let surface_id = app.open_panel_id().unwrap_or_else(|| appid.to_string());
            let shown = match shell {
                Some(shell) => shell
                    .set_shell_surface_visible(&surface_id, true, None, edge)
                    .await
                    .is_ok(),
                None => false,
            };
            if shown {
                return Ok(app);
            }
            open_lxapp_in_region(
                shell,
                appid,
                region,
                edge,
                LxAppStartupOptions::new("").for_session(&app),
            )
        }
        LxAppOpenRegion::Sheet => Ok(app),
    }
}

/// Answer a link or a notification for an lxapp open as an aside or a sheet where it stands:
/// such an open asks for the main area, which that lxapp cannot take. `false` for any other.
pub async fn reopen_in_place(
    appid: &str,
    options: &LxAppStartupOptions,
) -> Result<bool, lingxia_error::Error> {
    let app = ensure_lxapp(appid, options.release_type)?;
    let region = match app.current_open_region() {
        Some(region @ (LxAppOpenRegion::Aside | LxAppOpenRegion::Sheet)) => region,
        Some(LxAppOpenRegion::Main) | None => return Ok(false),
    };
    let app = show_lxapp_in_region(Some(&app), appid, region, None).await?;
    app.deliver_reopen(options.clone())?;
    Ok(true)
}

pub fn open_lxapp(
    appid: &str,
    options: LxAppStartupOptions,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;

    let app = manager.for_open(appid, &options)?;
    app.open(options)?;
    Ok(app)
}

/// Bootstrap-TCB entry for reopening the configured control app at a page.
///
/// The app id must be the native-sealed home app id. A missing or stale
/// StandardApp instance is replaced with a ControlApp before navigation.
#[doc(hidden)]
pub fn open_control_lxapp_page(
    authority: &crate::NativeControlPlaneAuthority,
    appid: &str,
    options: LxAppStartupOptions,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    if !authority.validate() {
        return Err(lingxia_error::Error::not_supported(
            "control app bootstrap requires the live native host authority",
        ));
    }
    let expected = lingxia_host_config::home_app_id()
        .ok_or_else(|| lingxia_error::Error::internal("control app identity is not initialized"))?;
    if appid != expected {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "control app identity mismatch: expected {expected}, got {appid}"
        )));
    }
    let app = ensure_control_lxapp(authority, appid, options.release_type)?;
    if !app.is_control_app() {
        return Err(lingxia_error::Error::internal(format!(
            "current app session is not ControlApp: {appid}"
        )));
    }
    app.open(options)?;
    let current = super::runtime_registry::try_get(appid).ok_or_else(|| {
        lingxia_error::Error::not_found(format!("current control app session not found: {appid}"))
    })?;
    if !current.is_control_app() {
        return Err(lingxia_error::Error::internal(format!(
            "current app session is not ControlApp: {appid}"
        )));
    }
    Ok(current)
}

pub fn list_lxapps() -> Vec<LxAppRuntimeInfo> {
    let Some(manager) = super::runtime_registry::get_lxapps_manager() else {
        return Vec::new();
    };
    let mut apps: Vec<LxAppRuntimeInfo> = manager
        .lxapps
        .iter()
        .filter(|entry| !hidden_lxapp(entry.key()))
        .map(|entry| entry.value().runtime_info())
        .collect();
    apps.sort_by(|a, b| a.appid.cmp(&b.appid));
    apps
}

/// Re-resolve every lxapp that follows the product after its scheme moves.
///
/// Callers are the platforms' system-appearance callbacks and the product's own
/// setting, so this is also where a host still on `auto` reports its newly
/// resolved value.
pub fn refresh_auto_appearances() {
    super::host_appearance::refresh_host_appearance_system();
    let Some(manager) = super::runtime_registry::get_lxapps_manager() else {
        return;
    };
    let apps: Vec<_> = manager
        .lxapps
        .iter()
        .filter_map(|entry| {
            let app = entry.value().clone();
            // An lxapp that pinned a scheme in its manifest is not following.
            (app.appearance_state().preference == AppearancePreference::Auto).then_some(app)
        })
        .collect();
    crate::debug!(
        "appearance: the host changed; {} lxapps follow it",
        apps.len()
    );
    for app in apps {
        std::mem::drop(crate::executor::spawn(async move {
            let _ = app.refresh_appearance().await;
        }));
    }
}

pub fn close_lxapp(appid: &str) -> Result<(), lingxia_error::Error> {
    refuse_registered_owner(appid)?;
    let app = super::runtime_registry::try_get(appid)
        .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
    // Every host keeps its home lxapp: closing it would leave an empty host behind.
    if app.is_home_lxapp {
        return Err(lingxia_error::Error::not_supported(
            "the stable root main surface cannot be closed",
        ));
    }
    let session_id = app.session_id();
    if !app.begin_programmatic_close(session_id) {
        return Ok(());
    }
    // A sheet above this app goes first, so the host never hides a main under a sheet.
    if let Some(sheet) = super::release_active_sheet(appid).filter(|sheet| sheet != appid) {
        super::notify_sheet_closed(&sheet, "owner_closed");
        let _ = close_lxapp(&sheet);
    }
    // Leave the navigation stack before the shutdown hides the webview, so
    // the host's hide path restores the previous lxapp (not the closing one)
    // as the visible content.
    if let Some(manager) = super::runtime_registry::get_lxapps_manager() {
        manager.leave_stack(appid);
    }
    app.shutdown()?;
    app.complete_programmatic_close(session_id);
    app.close_window_surfaces(CloseReason::Programmatic);
    Ok(())
}

/// Permanently retire an instance, including a capsule-closed app. Starts teardown
/// synchronously; await the returned future to confirm Logic shutdown.
/// Unlike capsule close, the next open creates a fresh instance and session id.
pub fn terminate_lxapp(
    appid: &str,
) -> Result<
    impl std::future::Future<Output = Result<(), lingxia_error::Error>> + Send + 'static,
    lingxia_error::Error,
> {
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
    let app = manager.retire_lxapp(appid)?;
    Ok(async move {
        let mut stopped = app.logic_contexts.subscribe();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stopped.wait_for(|count| *count == 0),
        )
        .await
        .map_err(|_| {
            lingxia_error::Error::internal(format!("Timed out terminating Logic for {}", app.appid))
        })?
        .map_err(|_| {
            lingxia_error::Error::internal(format!(
                "Logic termination channel closed for {}",
                app.appid
            ))
        })?;
        Ok(())
    })
}

pub fn restart_lxapp(appid: &str) -> Result<(), lingxia_error::Error> {
    let app = super::runtime_registry::try_get(appid)
        .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
    app.restart()
}

pub fn uninstall_lxapp(appid: &str) -> Result<(), lingxia_error::Error> {
    refuse_registered_owner(appid)?;
    let manager = super::runtime_registry::get_lxapps_manager()
        .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
    let app = if let Some(app) = super::runtime_registry::try_get(appid) {
        manager.destroy_lxapp_with_options(appid, true);
        app
    } else {
        manager
            .lxapps
            .iter()
            .next()
            .map(|entry| entry.value().clone())
            .ok_or_else(|| lingxia_error::Error::internal("No LxApp runtime available"))?
    };
    let updater = UpdateManager::new(app);
    updater.uninstall_all(appid)
}

pub fn installed_lxapp_path(appid: &str, release_type: Channel) -> Option<String> {
    metadata::get(appid, release_type)
        .ok()
        .flatten()
        .map(|record| record.install_path)
}

pub fn create_page_instance(
    req: CreatePageInstanceRequest,
) -> Result<CreatedPageInstance, lingxia_error::Error> {
    let app = super::runtime_registry::try_get(&req.appid)
        .ok_or_else(|| lingxia_error::Error::not_found(req.appid.clone()))?;
    app.create_page_instance_for_host(req.owner, req.target, req.query, req.surface, req.named_by)
}

pub fn notify_page_instance(
    id: &PageInstanceId,
    event: PageInstanceEvent,
) -> Result<(), lingxia_error::Error> {
    let page = super::runtime_registry::find_page_by_instance_id(id.as_str())
        .ok_or_else(|| lingxia_error::Error::not_found(format!("page instance id: {}", id)))?;
    let app = super::runtime_registry::try_get(&page.appid())
        .ok_or_else(|| lingxia_error::Error::not_found(page.appid()))?;
    app.notify_page_instance(id, event)
}

pub fn notify_page_instance_by_id(
    id: &str,
    event: PageInstanceEvent,
) -> Result<(), lingxia_error::Error> {
    let id = PageInstanceId::parse(id.to_string())
        .ok_or_else(|| lingxia_error::Error::invalid_arg("page instance id must not be empty"))?;
    notify_page_instance(&id, event)
}

pub fn dispose_page_instance(
    id: &PageInstanceId,
    reason: CloseReason,
) -> Result<(), lingxia_error::Error> {
    let page = super::runtime_registry::find_page_by_instance_id(id.as_str())
        .ok_or_else(|| lingxia_error::Error::not_found(format!("page instance id: {}", id)))?;
    let app = super::runtime_registry::try_get(&page.appid())
        .ok_or_else(|| lingxia_error::Error::not_found(page.appid()))?;
    app.dispose_page_instance(id, reason)?;
    app.release_start_page_hold();
    Ok(())
}

pub fn dispose_page_instance_by_id(
    id: &str,
    reason: CloseReason,
) -> Result<(), lingxia_error::Error> {
    let id = PageInstanceId::parse(id.to_string())
        .ok_or_else(|| lingxia_error::Error::invalid_arg("page instance id must not be empty"))?;
    dispose_page_instance(&id, reason)
}

/// Triggers memory cleanup for LxApps.
/// This function should be called by the platform when the system is under memory pressure.
pub fn on_low_memory() {
    info!(
        "on_low_memory: discarding hidden-main tab WebViews and hidden surface pages, then evicting an unused lxapp or windowless Logic"
    );
    super::page_discard::enforce_page_webview_budget_with_limit(0);
    super::surface_retention::release_retained_surfaces();
    if let Some(manager) = super::runtime_registry::get_lxapps_manager() {
        let apps: Vec<_> = manager
            .lxapps
            .iter()
            .map(|entry| entry.value().clone())
            .collect();
        for app in apps {
            app.reclaim_hidden_surface_pages();
        }
        #[cfg(feature = "js-appservice")]
        manager.evict_for_low_memory();
        #[cfg(not(feature = "js-appservice"))]
        manager.evict_lru_lxapp();
    }
}

/// Get the current lxapp from the navigation stack and its current page path/session.
/// Returns (appid, current_page_path, session_id) or empty/0 if not found.
pub fn get_current_lxapp() -> (String, String, u64) {
    if let Some(manager) = super::runtime_registry::get_lxapps_manager()
        && let Some(current_appid) = manager.peek_lxapp_stack()
        && let Some(lxapp) = manager.lxapps.get(&current_appid)
    {
        let current_path = lxapp.peek_current_page_path().unwrap_or_default();
        let current_session = lxapp.session_id();
        info!(
            "Peek {}:{} (session={}) from lxapp stack",
            current_appid, current_path, current_session
        );
        return (current_appid, current_path, current_session);
    }
    (String::new(), String::new(), 0)
}

/// Move an opened lxapp to the top of the runtime navigation stack.
pub fn mark_lxapp_active(appid: &str) -> bool {
    super::runtime_registry::get_lxapps_manager().is_some_and(|manager| manager.make_current(appid))
}

/// The whole app left the screen or came back to it. A host names the lxapp in front; the ones
/// shown beside, over or under it hear so too, each with its visible pages.
pub fn notify_host_seen(appid: &str, seen: bool) {
    tell_host_seen(Some(appid), seen);
}

pub(crate) fn tell_host_seen(appid: Option<&str>, seen: bool) {
    let Some(manager) = super::runtime_registry::get_lxapps_manager() else {
        return;
    };
    let apps: Vec<_> = (manager.lxapps.iter())
        .map(|entry| entry.value().clone())
        .collect();
    for app in apps {
        let named = appid == Some(app.appid.as_str());
        let moves =
            !app.in_tray() && ((app.moves_with_host(seen) && !app.is_desktop_main()) || named);
        if !seen {
            app.move_pages_with_host(false, moves);
        }
        if moves {
            let _ = notify_lxapp_host_visibility(&app.appid, seen);
        }
        if seen {
            app.move_pages_with_host(true, moves && app.is_shown());
        }
    }
}

pub fn notify_lxapp_host_visibility(
    appid: &str,
    visible: bool,
) -> Result<(), lingxia_error::Error> {
    notify_lxapp_host_visibility_for_session(appid, None, visible)
}

/// Ignore late host events from an earlier session of the same app.
pub fn notify_lxapp_host_visibility_by_session(
    appid: &str,
    session: u64,
    visible: bool,
) -> Result<(), lingxia_error::Error> {
    notify_lxapp_host_visibility_for_session(appid, Some(session), visible)
}

fn notify_lxapp_host_visibility_for_session(
    appid: &str,
    session: Option<u64>,
    visible: bool,
) -> Result<(), lingxia_error::Error> {
    let app = super::runtime_registry::try_get(appid)
        .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
    if session.is_some_and(|session| session != app.session_id()) {
        return Ok(());
    }
    // Destroying a WebView publishes its final host visibility asynchronously.
    // The close-specific onHide is queued before shutdown, so this late event
    // must not target an AppService that is already terminating.
    if matches!(
        app.status(),
        LxAppSessionStatus::Closing | LxAppSessionStatus::Closed
    ) {
        return Ok(());
    }
    let args = if visible {
        crate::lifecycle::AppServiceEventReason::Foreground
    } else {
        crate::lifecycle::AppServiceEventReason::Background
    }
    .to_args();
    app.appservice_notify(
        if visible {
            crate::lifecycle::AppServiceEvent::OnShow
        } else {
            crate::lifecycle::AppServiceEvent::OnHide
        },
        Some(args),
    )
}

/// Deliver a native visibility event to the page at `path`. Returns false
/// when the app is already closing and the event was ignored.
pub fn notify_page_host_visibility(
    appid: &str,
    path: &str,
    visible: bool,
) -> Result<bool, lingxia_error::Error> {
    notify_selected_page_host_visibility(appid, visible, |app| app.require_page(path))
}

/// Same as `notify_page_host_visibility`, but only for the instance and
/// session named by the full WebView tag, so a late event from a departing
/// instance cannot reach another instance of the same route.
pub fn notify_page_host_visibility_by_webtag(
    appid: &str,
    webtag: &str,
    visible: bool,
) -> Result<bool, lingxia_error::Error> {
    notify_selected_page_host_visibility(appid, visible, |app| {
        app.get_page_by_webtag(webtag)
            .ok_or_else(|| lingxia_error::Error::not_found(webtag.to_string()))
    })
}

fn notify_selected_page_host_visibility(
    appid: &str,
    visible: bool,
    select: impl FnOnce(&LxApp) -> Result<PageInstance, lingxia_error::Error>,
) -> Result<bool, lingxia_error::Error> {
    let app = super::runtime_registry::try_get(appid)
        .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
    if matches!(
        app.status(),
        LxAppSessionStatus::Closing | LxAppSessionStatus::Closed
    ) {
        return Ok(false);
    }
    let page = select(&app)?;
    if visible {
        app.tray_page_visibility(&page, true);
    }
    if app.holds_page_show(&page, visible) {
        return Ok(true);
    }
    page.dispatch_lifecycle_event(if visible {
        crate::lifecycle::PageLifecycleEvent::OnShow
    } else {
        crate::lifecycle::PageLifecycleEvent::OnHide
    });
    if visible {
        page.mark_active();
    } else {
        app.tray_page_visibility(&page, false);
    }
    Ok(true)
}

/// Deliver a visibility change to whatever page `appid` currently shows; for
/// shell changes (an aside slot collapsing) that hide an app without any
/// WebView detaching.
pub(crate) fn notify_current_page_host_visibility(appid: &str, visible: bool) -> bool {
    notify_selected_page_host_visibility(appid, visible, |app| app.current_page()).unwrap_or(false)
}

/// Check if pull-to-refresh is enabled for a specific page
/// Returns false if the app or page is not found
pub fn is_pull_down_refresh_enabled(appid: &str, path: &str) -> bool {
    super::runtime_registry::try_get(appid)
        .map(|lxapp| lxapp.is_pull_down_refresh_enabled(path))
        .unwrap_or(false)
}

/// Check whether a given appid is currently opened (in-memory and marked opened).
pub fn is_lxapp_open(lxappid: &str) -> bool {
    if let Some(manager) = super::runtime_registry::get_lxapps_manager()
        && let Some(app) = manager.lxapps.get(lxappid)
    {
        return app.is_opened();
    }
    false
}

/// Native-host bootstrap and navigation for a host-bundled ControlSurface lxapp
/// (e.g. `app.lingxia.browser` system pages).
#[doc(hidden)]
pub fn open_control_surface_lxapp_page(
    authority: &crate::NativeControlPlaneAuthority,
    appid: &str,
    options: LxAppStartupOptions,
) -> Result<Arc<LxApp>, lingxia_error::Error> {
    if !authority.validate() {
        return Err(lingxia_error::Error::not_supported(
            "control surface bootstrap requires the live native host authority",
        ));
    }
    let app = ensure_control_surface_lxapp(authority, appid, options.release_type)?;
    if app.app_session_class() != AppSessionClass::ControlSurface {
        return Err(lingxia_error::Error::internal(format!(
            "current app session is not ControlSurface: {appid}"
        )));
    }
    app.open(options)?;
    let current = super::runtime_registry::try_get(appid).ok_or_else(|| {
        lingxia_error::Error::internal(format!(
            "control surface session disappeared after open: {appid}"
        ))
    })?;
    if current.app_session_class() != AppSessionClass::ControlSurface {
        return Err(lingxia_error::Error::internal(format!(
            "current app session is not ControlSurface after open: {appid}"
        )));
    }
    Ok(current)
}
