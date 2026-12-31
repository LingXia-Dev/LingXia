//! The host app's windows: list, focus, capture, and mouse and keyboard input. Products that
//! declare `appUse` answer these over the local control socket, so nothing here needs the
//! development features.

/// Resolve a host window selector for screenshot/pointer commands.
/// Defaults to the app's main window (`None` or `"main"`), while `"focused"`
/// selects the currently focused window and any other value selects by window id.
async fn resolve_host_window(
    platform: &lingxia_platform::Platform,
    window_id: Option<&str>,
    default_to_main: bool,
) -> Result<lingxia_platform::traits::screenshot::WindowInfo, String> {
    use lingxia_platform::traits::prelude::*;
    match window_id {
        None if default_to_main => {
            if let Ok(windows) = platform.list_app_windows().await
                && let Some(main) = windows.into_iter().find(|w| w.main)
            {
                return Ok(main);
            }
            platform
                .resolve_app_window(None)
                .await
                .map_err(|err| err.to_string())
        }
        Some("main") => {
            if let Ok(windows) = platform.list_app_windows().await
                && let Some(main) = windows.into_iter().find(|w| w.main)
            {
                return Ok(main);
            }
            platform
                .resolve_app_window(None)
                .await
                .map_err(|err| err.to_string())
        }
        Some("focused") => {
            if let Ok(windows) = platform.list_app_windows().await
                && let Some(focused) = windows.into_iter().find(|w| w.focused)
            {
                return Ok(focused);
            }
            platform
                .resolve_app_window(None)
                .await
                .map_err(|err| err.to_string())
        }
        other => platform
            .resolve_app_window(other)
            .await
            .map_err(|err| err.to_string()),
    }
}

/// Captures a host window and returns the concrete window selected alongside
/// the PNG, so screenshot coordinates can be fed back into app input safely.
/// Defaults to the app's main window (not a transient overlay).
pub(crate) async fn take_app_screenshot_with_info(
    window_id: Option<&str>,
) -> Result<(lingxia_platform::traits::screenshot::WindowInfo, Vec<u8>), String> {
    use lingxia_platform::traits::prelude::*;
    let platform =
        lxapp::get_platform().ok_or_else(|| "platform is not initialized".to_string())?;
    let window = resolve_host_window(&platform, window_id, true).await?;
    let bytes = platform
        .take_app_screenshot(Some(&window.id))
        .await
        .map_err(|err| err.to_string())?;
    Ok((window, bytes))
}

/// Bring a host app window in front of other apps' windows, activating the
/// app and making the window key. The app raises its own window, so this
/// needs no Accessibility permission.
pub(crate) async fn focus_app_window(
    window_id: Option<&str>,
) -> Result<lingxia_platform::traits::screenshot::WindowInfo, String> {
    use lingxia_platform::traits::prelude::*;
    let platform =
        lxapp::get_platform().ok_or_else(|| "platform is not initialized".to_string())?;
    use lingxia_platform::traits::host::{RaiseMode, Raised};
    match platform
        .require_desktop("raising an app window")
        .map_err(|err| err.to_string())?
        .raise_window(window_id, RaiseMode::FrontAndFocus)
        .await
        .map_err(|err| err.to_string())?
    {
        Raised::Front(window) => Ok(window),
        other => Err(format!("unexpected raise answer: {other:?}")),
    }
}

/// Enumerate the host app's top-level windows. Mobile platforms return a
/// single entry; desktop platforms return one entry per open window.
pub(crate) async fn list_app_windows()
-> Result<Vec<lingxia_platform::traits::screenshot::WindowInfo>, String> {
    use lingxia_platform::traits::prelude::*;
    let platform =
        lxapp::get_platform().ok_or_else(|| "platform is not initialized".to_string())?;
    platform
        .list_app_windows()
        .await
        .map_err(|err| err.to_string())
}

/// Dispatch mouse input to the host app's window.
///
/// Coordinates use platform window-content units: client pixels on Windows
/// and points on macOS, with origin at the top-left corner.
/// Defaults to the app's main window when `window_id` is omitted or `"main"`.
pub(crate) async fn perform_app_mouse(
    mut request: lingxia_platform::traits::mouse::AppMouseRequest,
) -> Result<lingxia_platform::traits::mouse::AppMouseResult, String> {
    use lingxia_platform::traits::prelude::*;
    let platform =
        lxapp::get_platform().ok_or_else(|| "platform is not initialized".to_string())?;
    if matches!(
        request.window_id.as_deref(),
        None | Some("main") | Some("focused")
    ) {
        let window = resolve_host_window(&platform, request.window_id.as_deref(), true).await?;
        request.window_id = Some(window.id);
    }
    platform
        .require_desktop("app mouse input")
        .map_err(|err| err.to_string())?
        .perform_app_mouse(request)
        .await
        .map_err(|err| err.to_string())
}

/// Dispatch keyboard input to the host app's focused window control.
/// Defaults to the focused window inside the app (including a focused feedback overlay).
pub(crate) async fn perform_app_keyboard(
    mut request: lingxia_platform::traits::keyboard::AppKeyboardRequest,
) -> Result<lingxia_platform::traits::keyboard::AppKeyboardResult, String> {
    use lingxia_platform::traits::prelude::*;
    #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
    {
        use lingxia_platform::traits::keyboard::AppKeyboardAction::{Down, Up};
        if matches!(&request.action, Down { key } | Up { key } if key == "space") {
            // A page-test action cannot deliver a hardware key to the focused window.
            return Err("E_NOT_SUPPORTED: hardware key injection is unavailable".into());
        }
    }
    let platform =
        lxapp::get_platform().ok_or_else(|| "platform is not initialized".to_string())?;
    // On Windows the focused control may belong to a cover or a web view over the GPU page.
    #[cfg(feature = "devtool")]
    if let Some(app) = lxapp::try_get(&lxapp::get_current_lxapp().0) {
        let native = native_keyboard_action(&request.action);
        if native
            && request.window_id.as_deref() == Some("overlay")
            && matches!(request.action.kind(), "down" | "up")
        {
            if lxapp::automation::feedback_state(&app)["focused"] != true {
                return Err("E_NOT_SUPPORTED: the overlay does not have keyboard focus".into());
            }
            request.window_id = None;
        }
        #[cfg(target_os = "macos")]
        if !native
            && matches!(
                request.window_id.as_deref(),
                None | Some("focused" | "main")
            )
        {
            // A sheet can be key while the page keeps its editor focus. A float can
            // host the page in a window of its own, so compare actual window IDs.
            let windows = platform
                .list_app_windows()
                .await
                .map_err(|e| e.to_string())?;
            let frame = match lxapp::automation::gesture_target(&app, None) {
                Ok(target) => platform.gesture_window_frame(target).await.ok(),
                Err(_) => None,
            };
            if let Some(id) = native_keyboard_window(
                &windows,
                request.window_id.as_deref(),
                frame.as_ref().map(|frame| frame.window_id.as_str()),
            ) {
                request.window_id = Some(id);
            }
        }
        let target_overlay = request.window_id.as_deref() == Some("overlay")
            || (!native
                && matches!(request.window_id.as_deref(), None | Some("focused"))
                && lxapp::automation::feedback_state(&app)
                    .get("focused")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false));
        if target_overlay {
            lxapp::automation::feedback_keyboard(&app, &request.action).await?;
            return Ok(lingxia_platform::traits::keyboard::AppKeyboardResult {
                window_id: "overlay".to_string(),
                action: request.action.kind().to_owned(),
                modifier_reliability: None,
            });
        }
        if !cfg!(windows)
            && matches!(
                request.window_id.as_deref(),
                None | Some("focused") | Some("main")
            )
            && !native
            && lxapp::automation::page_is_gpu(&app, None)
        {
            lxapp::automation::gpu_page_keyboard(&app, &request.action).await?;
            let window =
                resolve_host_window(&platform, request.window_id.as_deref(), false).await?;
            return Ok(lingxia_platform::traits::keyboard::AppKeyboardResult {
                window_id: window.id,
                action: request.action.kind().to_owned(),
                modifier_reliability: None,
            });
        }
    }
    if matches!(request.window_id.as_deref(), Some("main") | Some("focused")) {
        let window = resolve_host_window(&platform, request.window_id.as_deref(), false).await?;
        request.window_id = Some(window.id);
    }
    platform
        .require_desktop("app keyboard input")
        .map_err(|err| err.to_string())?
        .perform_app_keyboard(request)
        .await
        .map_err(|err| err.to_string())
}

#[cfg(any(feature = "devtool", all(test, any(target_os = "macos", windows))))]
fn native_keyboard_action(action: &lingxia_platform::traits::keyboard::AppKeyboardAction) -> bool {
    use lingxia_platform::traits::keyboard::{AppKeyboardAction, AppKeyboardModifier};
    match action {
        AppKeyboardAction::Down { key } | AppKeyboardAction::Up { key } => {
            cfg!(any(target_os = "macos", windows)) && key == "space"
        }
        // AppKit handles window and menu shortcuts. The in-process path takes Shift alone.
        AppKeyboardAction::Press { modifiers, .. } => {
            cfg!(target_os = "macos") && modifiers.iter().any(|m| *m != AppKeyboardModifier::Shift)
        }
        AppKeyboardAction::Type { .. } => false,
    }
}

#[cfg(all(
    test,
    any(target_os = "android", target_os = "ios", target_env = "ohos")
))]
#[tokio::test]
async fn mobile_host_space_edges_cannot_fall_through_to_a_page_action() {
    for kind in ["down", "up"] {
        let request = serde_json::from_value(serde_json::json!({
            "action": {"kind": kind, "key": "space"}
        }))
        .unwrap();
        let error = perform_app_keyboard(request).await.unwrap_err();
        assert!(error.starts_with("E_NOT_SUPPORTED:"));
    }
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn host_space_edges_bypass_the_gpu_shortcut_but_a_press_does_not() {
    let native = |kind: &str, key: &str| {
        let action = serde_json::from_value(serde_json::json!({"kind": kind, "key": key})).unwrap();
        native_keyboard_action(&action)
    };
    assert!(native("down", "space"));
    assert!(native("up", "space"));
    assert!(!native("press", "space"));
    assert!(!native("down", "enter"));
}

#[cfg(any(test, all(feature = "devtool", target_os = "macos")))]
fn native_keyboard_window(
    windows: &[lingxia_platform::traits::screenshot::WindowInfo],
    selector: Option<&str>,
    page_window: Option<&str>,
) -> Option<String> {
    let target = windows.iter().find(|window| match selector {
        Some("main") => window.main,
        None | Some("focused") => window.focused,
        _ => false,
    })?;
    (Some(target.id.as_str()) != page_window).then(|| target.id.clone())
}

#[test]
fn a_key_sheet_or_another_app_window_takes_keys_unless_the_page_owns_it() {
    use lingxia_platform::traits::screenshot::WindowInfo;
    let window = |id: &str, main, focused| WindowInfo {
        id: id.into(),
        title: String::new(),
        main,
        focused,
        visible: true,
        width: 400,
        height: 300,
    };
    let mut windows = [window("1", true, false), window("2", false, true)];
    for selector in [None, Some("focused")] {
        for page in [Some("1"), None] {
            assert_eq!(
                native_keyboard_window(&windows, selector, page).as_deref(),
                Some("2")
            );
        }
        assert_eq!(native_keyboard_window(&windows, selector, Some("2")), None);
    }
    assert_eq!(
        native_keyboard_window(&windows, Some("main"), Some("1")),
        None
    );
    assert_eq!(
        native_keyboard_window(&windows, Some("main"), Some("2")).as_deref(),
        Some("1")
    );
    windows[1].focused = false;
    assert_eq!(native_keyboard_window(&windows, None, Some("1")), None);
}
