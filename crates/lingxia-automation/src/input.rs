//! `page.pointer` / `page.key` — app-window input at page coordinates, the JS
//! mapping of `lxdev host pointer|key`. Both dispatch the same platform
//! requests as the devtool handlers (`app.mouse` / `app.keyboard` RPCs), so
//! coordinates, buttons, and the modifier vocabulary can never drift.

use crate::resolve::json_to_js;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use crate::resolve::resolve_lxapp_by_id;
use crate::{auto_err, require_host_context};
use lingxia_platform::traits::{keyboard, mouse};
use rong::{FromJSObject, HostError, JSContext, JSResult, JSValue, js_class, js_method};
use std::sync::Arc;

fn illegal_ctor() -> rong::RongJSError {
    HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into()
}

/// Parse the `at: [x, y]` coordinate form (page CSS pixels).
fn point(at: &[f64], flag: &str) -> JSResult<(f64, f64)> {
    match at {
        [x, y] if x.is_finite() && y.is_finite() => Ok((*x, *y)),
        [_, _] => Err(crate::error::invalid_arg(format!(
            "{flag}: coordinates must be finite"
        ))),
        _ => Err(crate::error::invalid_arg(format!(
            "{flag}: expected [x, y]"
        ))),
    }
}

async fn resolve_window_id(
    platform: &lingxia_platform::Platform,
    window: Option<String>,
    default_to_main: bool,
) -> JSResult<Option<String>> {
    use lingxia_platform::traits::prelude::*;
    match window.as_deref() {
        None if default_to_main => {
            if let Ok(windows) = platform.list_app_windows().await
                && let Some(main) = windows.into_iter().find(|w| w.main)
            {
                return Ok(Some(main.id));
            }
            Ok(None)
        }
        Some("main") => {
            if let Ok(windows) = platform.list_app_windows().await
                && let Some(main) = windows.into_iter().find(|w| w.main)
            {
                return Ok(Some(main.id));
            }
            Ok(None)
        }
        Some("focused") => {
            if let Ok(windows) = platform.list_app_windows().await
                && let Some(focused) = windows.into_iter().find(|w| w.focused)
            {
                return Ok(Some(focused.id));
            }
            Ok(None)
        }
        _ => Ok(window),
    }
}

async fn app_mouse(
    ctx: &JSContext,
    window: Option<String>,
    action: mouse::AppMouseAction,
) -> JSResult<JSValue> {
    require_host_context(ctx)?;
    use lingxia_platform::traits::prelude::*;
    let platform = lxapp::get_platform()
        .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?;
    let window_id = resolve_window_id(&platform, window, true).await?;
    let result = platform
        .require_desktop("app mouse input")
        .map_err(|err| auto_err(err.to_string()))?
        .perform_app_mouse(mouse::AppMouseRequest { window_id, action })
        .await
        .map_err(|err| auto_err(err.to_string()))?;
    let json =
        serde_json::to_value(&result).map_err(|err| crate::error::internal(err.to_string()))?;
    json_to_js(ctx, &crate::resolve::camel_keys(json))
}

async fn app_keyboard(
    ctx: &JSContext,
    window: Option<String>,
    action: keyboard::AppKeyboardAction,
) -> JSResult<JSValue> {
    require_host_context(ctx)?;
    use lingxia_platform::traits::prelude::*;
    let platform = lxapp::get_platform()
        .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?;
    let result = platform
        .require_desktop("app keyboard input")
        .map_err(|err| auto_err(err.to_string()))?
        .perform_app_keyboard(keyboard::AppKeyboardRequest {
            window_id: window,
            action,
        })
        .await
        .map_err(|err| auto_err(err.to_string()))?;
    let json =
        serde_json::to_value(&result).map_err(|err| crate::error::internal(err.to_string()))?;
    json_to_js(ctx, &crate::resolve::camel_keys(json))
}

fn mouse_button(raw: &Option<String>) -> JSResult<mouse::AppMouseButton> {
    match raw.as_deref().map(str::trim) {
        None | Some("") | Some("left") => Ok(mouse::AppMouseButton::Left),
        Some("right") => Ok(mouse::AppMouseButton::Right),
        Some("middle") => Ok(mouse::AppMouseButton::Middle),
        Some(other) => Err(crate::error::invalid_arg(format!(
            "unknown button '{other}' (expected left | right | middle)"
        ))),
    }
}

/// The canonical cross-platform modifier vocabulary (`ctrl | shift | alt |
/// meta`); `meta` maps to the platform meta key (Command / Windows key).
fn keyboard_modifiers(raw: &Option<Vec<String>>) -> JSResult<Vec<keyboard::AppKeyboardModifier>> {
    raw.iter()
        .flatten()
        .map(|value| match value.trim() {
            "ctrl" => Ok(keyboard::AppKeyboardModifier::Control),
            "shift" => Ok(keyboard::AppKeyboardModifier::Shift),
            "alt" => Ok(keyboard::AppKeyboardModifier::Option),
            "meta" => Ok(keyboard::AppKeyboardModifier::Command),
            other => Err(crate::error::invalid_arg(format!(
                "unknown modifier '{other}' (expected ctrl | shift | alt | meta)"
            ))),
        })
        .collect()
}

// ===================== page.pointer.* =====================

#[js_class(clone)]
pub(crate) struct JSPagePointer {
    appid: Arc<str>,
}

impl JSPagePointer {
    pub(crate) fn new(appid: Arc<str>) -> Self {
        Self { appid }
    }

    /// A page point as a point of the window that hosts the page.
    async fn page_point(
        &self,
        at: &[f64],
        flag: &str,
        window: Option<String>,
    ) -> JSResult<(f64, f64, Option<String>)> {
        let (x, y) = point(at, flag)?;

        #[cfg(target_os = "windows")]
        {
            let app = resolve_lxapp_by_id(self.appid.as_ref())?;
            let (page, _) = lxapp::automation::resolve_page(&app, None).map_err(auto_err)?;
            let content = lingxia_windows_contract::find_webview_content_window(&page.webtag())
                .ok_or_else(|| {
                    crate::error::invalid_state(
                        "current page is not attached to a Windows host window",
                    )
                })?;
            let actual_window = content.window.to_string();
            if let Some(requested) = window.as_deref()
                && !windows_window_id_matches(requested, content.window)
            {
                return Err(crate::error::invalid_arg(format!(
                    "window {requested} does not host the current page (expected {actual_window})"
                )));
            }
            Ok((
                f64::from(content.content_left) + x * content.scale,
                f64::from(content.content_top) + y * content.scale,
                Some(actual_window),
            ))
        }

        #[cfg(target_os = "macos")]
        {
            use lingxia_platform::traits::prelude::*;
            let app = resolve_lxapp_by_id(self.appid.as_ref())?;
            let target = lxapp::automation::gesture_target(&app, None).map_err(auto_err)?;
            let frame = lxapp::get_platform()
                .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?
                .gesture_window_frame(target)
                .await
                .map_err(|err| auto_err(err.to_string()))?;
            if let Some(requested) = window.as_deref()
                && requested.trim() != frame.window_id
            {
                return Err(crate::error::invalid_arg(format!(
                    "window {requested} does not host the current page (expected {})",
                    frame.window_id
                )));
            }
            let (x, y) = frame.window_point(x, y);
            Ok((x, y, Some(frame.window_id)))
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = &self.appid;
            Ok((x, y, window))
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_window_id_matches(raw: &str, expected: isize) -> bool {
    let raw = raw.trim();
    raw.parse::<usize>()
        .ok()
        .or_else(|| {
            raw.strip_prefix("0x")
                .or_else(|| raw.strip_prefix("0X"))
                .and_then(|hex| usize::from_str_radix(hex, 16).ok())
        })
        .is_some_and(|value| value == expected as usize)
}

#[derive(FromJSObject)]
struct PointerAt {
    /// Target coordinate as `[x, y]` in page (CSS) pixels.
    at: Vec<f64>,
    window: Option<String>,
}

#[derive(FromJSObject)]
struct PointerButtonAt {
    at: Vec<f64>,
    button: Option<String>,
    window: Option<String>,
}

#[derive(FromJSObject)]
struct PointerClick {
    at: Vec<f64>,
    button: Option<String>,
    #[js_name = "clickCount"]
    count: Option<u8>,
    window: Option<String>,
}

#[derive(FromJSObject)]
struct PointerDrag {
    from: Vec<f64>,
    to: Vec<f64>,
    button: Option<String>,
    window: Option<String>,
}

#[derive(FromJSObject)]
struct PointerScroll {
    at: Vec<f64>,
    dx: Option<f64>,
    dy: Option<f64>,
    window: Option<String>,
}

#[js_class(rename = "PagePointer")]
impl JSPagePointer {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    #[js_method(rename = "move")]
    async fn pointer_move(&self, ctx: JSContext, o: PointerAt) -> JSResult<JSValue> {
        let (x, y, window) = self.page_point(&o.at, "at", o.window).await?;
        app_mouse(&ctx, window, mouse::AppMouseAction::Move { x, y }).await
    }

    #[js_method]
    async fn down(&self, ctx: JSContext, o: PointerButtonAt) -> JSResult<JSValue> {
        let (x, y, window) = self.page_point(&o.at, "at", o.window).await?;
        let button = mouse_button(&o.button)?;
        app_mouse(&ctx, window, mouse::AppMouseAction::Down { x, y, button }).await
    }

    #[js_method]
    async fn up(&self, ctx: JSContext, o: PointerButtonAt) -> JSResult<JSValue> {
        let (x, y, window) = self.page_point(&o.at, "at", o.window).await?;
        let button = mouse_button(&o.button)?;
        app_mouse(&ctx, window, mouse::AppMouseAction::Up { x, y, button }).await
    }

    #[js_method]
    async fn click(&self, ctx: JSContext, o: PointerClick) -> JSResult<JSValue> {
        let (x, y, window) = self.page_point(&o.at, "at", o.window).await?;
        let button = mouse_button(&o.button)?;
        let click_count = o.count.unwrap_or(1);
        if click_count == 0 {
            return Err(crate::error::invalid_arg(
                "clickCount must be greater than zero",
            ));
        }
        app_mouse(
            &ctx,
            window,
            mouse::AppMouseAction::Click {
                x,
                y,
                button,
                click_count,
            },
        )
        .await
    }

    #[js_method]
    async fn drag(&self, ctx: JSContext, o: PointerDrag) -> JSResult<JSValue> {
        let (from_x, from_y, window) = self.page_point(&o.from, "from", o.window).await?;
        let (to_x, to_y, _) = self.page_point(&o.to, "to", window.clone()).await?;
        let button = mouse_button(&o.button)?;
        app_mouse(
            &ctx,
            window,
            mouse::AppMouseAction::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
                button,
            },
        )
        .await
    }

    #[js_method]
    async fn scroll(&self, ctx: JSContext, o: PointerScroll) -> JSResult<JSValue> {
        let (x, y, window) = self.page_point(&o.at, "at", o.window).await?;
        app_mouse(
            &ctx,
            window,
            mouse::AppMouseAction::Scroll {
                x,
                y,
                dx: o.dx.unwrap_or(0.0),
                dy: o.dy.unwrap_or(0.0),
            },
        )
        .await
    }
}

// ===================== page.key.* =====================

#[js_class(clone)]
pub(crate) struct JSPageKey {
    lxapp: std::sync::Weak<lxapp::LxApp>,
}

impl JSPageKey {
    pub(crate) fn new(lxapp: std::sync::Weak<lxapp::LxApp>) -> Self {
        Self { lxapp }
    }

    /// This lxapp when its current page renders on the GPU.
    fn gpu_app(&self) -> Option<Arc<lxapp::LxApp>> {
        self.lxapp
            .upgrade()
            .filter(|app| lxapp::automation::page_is_gpu(app, None))
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::windows_window_id_matches;

    #[test]
    fn windows_window_ids_accept_decimal_and_hex_handles() {
        assert!(windows_window_id_matches("12322762", 12_322_762));
        assert!(windows_window_id_matches("0xBC07CA", 12_322_762));
        assert!(!windows_window_id_matches("0xBC07CB", 12_322_762));
    }
}

#[derive(FromJSObject)]
struct KeyType {
    text: String,
    raw: Option<bool>,
    window: Option<String>,
}

#[derive(FromJSObject)]
struct KeyPress {
    key: String,
    modifiers: Option<Vec<String>>,
    window: Option<String>,
}

#[js_class(rename = "PageKey")]
impl JSPageKey {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    #[js_method(rename = "type")]
    async fn key_type(&self, ctx: JSContext, o: KeyType) -> JSResult<JSValue> {
        if self.gpu_app().is_some() {
            require_host_context(&ctx)?;
            return Err(auto_err(
                "E_NOT_SUPPORTED: a GPU page takes text through locator type or fill",
            ));
        }
        app_keyboard(
            &ctx,
            o.window,
            keyboard::AppKeyboardAction::Type {
                text: o.text,
                raw: o.raw.unwrap_or(false),
            },
        )
        .await
    }

    #[js_method]
    async fn press(&self, ctx: JSContext, o: JSValue) -> JSResult<JSValue> {
        // A bare key name is the options object with only `key`.
        let o = if o.is_string() {
            KeyPress {
                key: o.to_rust::<String>()?,
                modifiers: None,
                window: None,
            }
        } else {
            o.to_rust::<KeyPress>()?
        };
        let modifiers = keyboard_modifiers(&o.modifiers)?;
        let action = keyboard::AppKeyboardAction::Press {
            key: o.key.clone(),
            modifiers: modifiers.clone(),
        };
        if let Some(app) = self.lxapp.upgrade() {
            let target_overlay = o.window.as_deref() == Some("overlay")
                || (matches!(o.window.as_deref(), None | Some("focused"))
                    && lxapp::automation::feedback_state(&app)
                        .get("focused")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false));
            if target_overlay {
                require_host_context(&ctx)?;
                lxapp::automation::feedback_keyboard(&app, &action)
                    .await
                    .map_err(auto_err)?;
                return json_to_js(
                    &ctx,
                    &serde_json::json!({ "windowId": "overlay", "action": "press" }),
                );
            }
        }
        if matches!(o.window.as_deref(), None | Some("focused") | Some("main"))
            && let Some(app) = self.gpu_app()
        {
            require_host_context(&ctx)?;
            let key = lxapp::automation::gpu_key_name(&o.key, &modifiers).map_err(auto_err)?;
            lxapp::automation::page_press(&app, None, &key, None, None)
                .await
                .map_err(auto_err)?;
            use lingxia_platform::traits::prelude::*;
            let platform = lxapp::get_platform()
                .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?;
            let resolved = resolve_window_id(&platform, o.window, false).await?;
            let window = platform
                .resolve_app_window(resolved.as_deref())
                .await
                .map_err(|err| auto_err(err.to_string()))?;
            return json_to_js(
                &ctx,
                &serde_json::json!({ "windowId": window.id, "action": "press" }),
            );
        }
        let platform = lxapp::get_platform()
            .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?;
        let resolved = resolve_window_id(&platform, o.window, false).await?;
        app_keyboard(&ctx, resolved, action).await
    }
}
