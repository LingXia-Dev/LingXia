//! Gestures on GPU pages: touch goes to the page's window through the message its touch
//! path reads, a trackpad through the precise scroll message it reads, mouse through posted
//! button messages. A WebView page takes no touch here; a trackpad reaches it as the wheel.
use super::Platform;
use super::mouse::{button_dblclk_message, button_message, button_mk, deepest_child_at};
use super::screenshot::resolve_screenshot_window;
use crate::traits::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FRAME_MS, FlingDirection, GestureDelivery,
    GestureEnd, GestureInput, GesturePoint, GestureShape, GestureTarget, HostCapability,
    InputReceiver, NativeGesture, PullRefreshIndicator, Receiver, TAP_GAP_MS, WHEEL_NOTCH,
    WindowFrame, tap_as_presses,
};
use crate::traits::mouse::AppMouseButton;
use async_trait::async_trait;
use lingxia_error::Error;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    ScreenToClient,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetClientRect, GetWindowRect, IsWindowVisible, PostMessageW,
    RegisterWindowMessageW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageTimeoutW, SetWindowPos, WM_GETTEXT, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};
use windows::core::BOOL;
use windows::core::w;

const MK_LBUTTON: usize = 0x0001;
const MK_CONTROL: usize = 0x0008;
/// The View's modifier bit for Ctrl, as the scroll message carries it.
const CTRL_BIT: usize = 8;
/// On a posted wheel message, above the 32 bits Windows defines: automation holds Ctrl, which a
/// posted message cannot put in the key state. A GPU page reads it apart from a touchpad pinch.
const HELD_CTRL: u64 = (CTRL_BIT as u64) << 40;
/// Windows' wheel units in a notch.
const WHEEL_DELTA: f64 = 120.0;
/// Ctrl + wheel zooms by this factor a notch, as the View counts it.
const ZOOM_PER_NOTCH: f64 = 1.2;

#[derive(Clone, Copy)]
struct Held {
    /// The pointer id the page window hears, stable from down to up.
    id: u64,
    input: GestureInput,
    button: AppMouseButton,
    /// The window the gesture went down in, and how its client maps from target points.
    window: isize,
    origin: (f64, f64),
    scale: f64,
    touch: bool,
    last: (f64, f64),
    /// A trackpad's first point, which the whole scroll reaches, and the window pixels of
    /// travel already posted: scroll messages carry whole pixels.
    anchor: (f64, f64),
    posted: (f64, f64),
    scrolled: bool,
    began: Instant,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn held() -> std::sync::MutexGuard<'static, HashMap<u64, Held>> {
    static HELD: OnceLock<Mutex<HashMap<u64, Held>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// The message the GPU page window's touch path reads (registered there under this name):
/// `wparam` packs the phase in its low byte and the finger id above it.
fn touch_message() -> u32 {
    // SAFETY: a constant name.
    unsafe { RegisterWindowMessageW(w!("LingXiaViewTouch")) }
}
/// The GPU page window's precise scroll: `wparam` packs the fingers' travel as two `i16` window
/// pixels, the phase at bit 32 and the View's modifier bits at bit 40 (registered there under
/// this name).
fn scroll_message() -> u32 {
    // SAFETY: a constant name.
    unsafe { RegisterWindowMessageW(w!("LingXiaViewScroll")) }
}

/// Visible push buttons under `window`, such as a failed page's recovery button.
fn child_buttons(window: isize) -> Vec<ChromeElement> {
    unsafe extern "system" fn visit(child: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the pair below, alive for the enumeration.
        let (window, found) = unsafe { &mut *(found.0 as *mut (HWND, Vec<ChromeElement>)) };
        let mut class = [0u16; 32];
        let mut text = [0u16; 512];
        // SAFETY: buffers of their stated lengths; reads of a live child.
        unsafe {
            let len = GetClassNameW(child, &mut class) as usize;
            let class = String::from_utf16_lossy(&class[..len]);
            // A GPU page's recovery panel carries its message as its window text.
            let role = if class.eq_ignore_ascii_case("button") {
                "button"
            } else if class == "LingXiaGpuRecovery" {
                "text"
            } else {
                return BOOL(1);
            };
            if !IsWindowVisible(child).as_bool() {
                return BOOL(1);
            }
            let mut copied = 0usize;
            let ok = SendMessageTimeoutW(
                child,
                WM_GETTEXT,
                WPARAM(text.len()),
                LPARAM(text.as_mut_ptr() as isize),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                200,
                Some(&mut copied),
            );
            let len = if ok.0 == 0 {
                0
            } else {
                copied.min(text.len().saturating_sub(1))
            };
            let mut rect = RECT::default();
            let _ = GetWindowRect(child, &mut rect);
            let mut origin = POINT {
                x: rect.left,
                y: rect.top,
            };
            let _ = ScreenToClient(*window, &mut origin);
            found.push(ChromeElement {
                label: String::from_utf16_lossy(&text[..len]),
                role: role.into(),
                scope: "window".into(),
                selected: false,
                bounds: [
                    f64::from(origin.x),
                    f64::from(origin.y),
                    f64::from(rect.right - rect.left),
                    f64::from(rect.bottom - rect.top),
                ],
            });
        }
        BOOL(1)
    }
    let mut found = (HWND(window as *mut _), Vec::new());
    // SAFETY: the callback only touches `found`, which outlives the call.
    unsafe {
        let _ = EnumChildWindows(
            Some(found.0),
            Some(visit),
            LPARAM(&mut found as *mut _ as isize),
        );
    }
    found.1
}

#[async_trait]
impl NativeGesture for Platform {
    // A desktop, as on macOS: a finger is there for a spec that asks for one.
    fn gesture_inputs(&self) -> Vec<GestureInput> {
        vec![GestureInput::Mouse, GestureInput::Trackpad]
    }

    fn host_capabilities(&self) -> Vec<HostCapability> {
        let mut capabilities = if super::shell::automation().is_some() {
            vec![HostCapability::Chrome, HostCapability::HostInput]
        } else {
            Vec::new()
        };
        if super::pull_to_refresh::has_indicator_reader() {
            capabilities.push(HostCapability::RefreshIndicator);
        }
        capabilities
    }

    async fn pull_refresh_indicator(
        &self,
        _app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        super::pull_to_refresh::windows_pull_refresh_indicator(webtag)
    }

    // Bounds are host client pixels: the unit a window gesture takes here.
    async fn chrome_elements(&self, scope: Option<String>) -> Result<Vec<ChromeElement>, Error> {
        let window = resolve_screenshot_window(None)?.0 as isize;
        let probe = super::shell::automation();
        // A peek's rows are `sidebar` elements; no other scope would return them.
        let reveal = scope.as_deref() == Some("sidebar");
        let mut elements = match probe {
            Some(probe) => {
                let (elements, opening) = probe.chrome_elements(window, reveal);
                if opening {
                    // The peek slides open before its rows can be pressed.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    probe.chrome_elements(window, reveal).0
                } else {
                    elements
                }
            }
            None => Vec::new(),
        };
        elements.extend(child_buttons(window));
        if let Some(scope) = scope {
            elements.retain(|element| element.scope == scope);
        }
        Ok(elements)
    }

    fn webview_page_gestures(&self) -> bool {
        false
    }

    async fn perform_app_gesture(
        &self,
        request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error> {
        perform(request).await
    }

    async fn orient_window(&self, landscape: bool) -> Result<[f64; 2], Error> {
        let window = resolve_screenshot_window(None)?.0 as isize;
        // The page decides the orientation, not the window: the sidebar and title bar make a
        // squarish window's page portrait. Resizing can also change that chrome (a narrow
        // window folds its sidebar), so the page is measured again after each turn.
        for _ in 0..3 {
            let (width, height) = client_size(window);
            let (pw, ph) = largest_page(window).unwrap_or((width, height));
            if (pw > ph) == landscape {
                break;
            }
            {
                let mut frame = RECT::default();
                let mut monitor = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                // SAFETY: reads and resizes a live top-level window; the resize is sent to its thread.
                unsafe {
                    let hwnd = HWND(window as *mut _);
                    GetWindowRect(hwnd, &mut frame)
                        .map_err(|e| Error::internal(format!("window rect: {e}")))?;
                    let _ = GetMonitorInfoW(
                        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                        &mut monitor,
                    );
                    let work = monitor.rcWork;
                    let chrome = (
                        f64::from(frame.right - frame.left) - pw,
                        f64::from(frame.bottom - frame.top) - ph,
                    );
                    // Windows caps a window at its work area: a page too tall to turn there
                    // shrinks until it fits.
                    let fit = ((f64::from(work.right - work.left) - chrome.0) / ph)
                        .min((f64::from(work.bottom - work.top) - chrome.1) / pw)
                        .min(1.0);
                    let width = (chrome.0 + ph * fit).round() as i32;
                    let height = (chrome.1 + pw * fit).round() as i32;
                    let left = frame.left.min(work.right - width).max(work.left);
                    let top = frame.top.min(work.bottom - height).max(work.top);
                    SetWindowPos(
                        hwnd,
                        None,
                        left,
                        top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                    .map_err(|e| Error::internal(format!("resize window: {e}")))?;
                }
            }
            // The shell lays out the resized window on its own thread.
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let (width, height) = client_size(window);
        // SAFETY: reads a window's DPI.
        let dpi = unsafe { GetDpiForWindow(HWND(window as *mut _)) };
        let scale = if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 };
        Ok([width / scale, height / scale])
    }

    async fn gesture_viewport(&self, target: GestureTarget) -> Result<[f64; 4], Error> {
        if let GestureTarget::Page { webtag, .. } = &target
            && let Some([width, height]) = lingxia_webview::platform::windows::find_webview_handler(
                &lingxia_surface::WebTag::from(webtag.as_str()),
            )
            .and_then(|handler| handler.content_viewport())
        {
            return Ok([0.0, 0.0, width, height]);
        }
        let (window, scale) = resolve(&target)?;
        let (width, height) = client_size(window);
        Ok([0.0, 0.0, width / scale, height / scale])
    }

    // Window points are client pixels here, so a page point covers `scale` of them.
    async fn gesture_window_frame(&self, target: GestureTarget) -> Result<WindowFrame, Error> {
        if let GestureTarget::Page { webtag, .. } = &target {
            let content = lingxia_windows_contract::find_webview_content_window(
                &lingxia_surface::WebTag::from(webtag.as_str()),
            )
            .ok_or_else(|| Error::not_found(format!("page {webtag} has no host window")))?;
            return Ok(WindowFrame {
                window_id: super::screenshot::window_id_of(content.window as usize),
                origin: [
                    f64::from(content.content_left),
                    f64::from(content.content_top),
                ],
                scale: [content.scale, content.scale],
            });
        }
        let (window, scale) = resolve(&target)?;
        Ok(WindowFrame {
            window_id: super::screenshot::window_id_of(window as usize),
            origin: [0.0, 0.0],
            scale: [scale, scale],
        })
    }

    async fn input_receiver(
        &self,
        target: GestureTarget,
        at: [f64; 2],
    ) -> Result<InputReceiver, Error> {
        let (host, window_point) = match &target {
            GestureTarget::Window { .. } => (resolve(&target)?.0, (at[0], at[1])),
            GestureTarget::Page { .. } => {
                let frame = self.gesture_window_frame(target.clone()).await?;
                let host = resolve_screenshot_window(Some(&frame.window_id))?.0 as isize;
                (
                    host,
                    (
                        frame.origin[0] + at[0] * frame.scale[0],
                        frame.origin[1] + at[1] * frame.scale[1],
                    ),
                )
            }
        };
        // The same walk a window press takes, so the answer is where the press lands.
        let window = GestureTarget::Window {
            window_id: Some(super::screenshot::window_id_of(host as usize)),
        };
        let (base, at_px) = popup_at(host, &window, window_point);
        let (child, client) = deepest_child_at(base, at_px);
        let (receiver, local_point) = receiver_of(host, base, child, client);
        Ok(InputReceiver {
            window_point: [window_point.0, window_point.1],
            receiver,
            local_point,
        })
    }

    async fn feedback_frame(&self, target: GestureTarget) -> Result<WindowFrame, Error> {
        let host = resolve(&target)?.0;
        let layer = feedback_popup(host)
            .ok_or_else(|| Error::not_found("no feedback layer shows over this window"))?;
        // The layer's client origin in the host's client pixels, which are window points here.
        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: maps between two live windows, and reads one's DPI.
        let dpi = unsafe {
            let _ = ClientToScreen(layer, &mut origin);
            let _ = ScreenToClient(HWND(host as *mut _), &mut origin);
            GetDpiForWindow(layer)
        };
        let scale = if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 };
        Ok(WindowFrame {
            window_id: super::screenshot::window_id_of(host as usize),
            origin: [f64::from(origin.x), f64::from(origin.y)],
            scale: [scale, scale],
        })
    }

    async fn perform_edge_back(
        &self,
        _window_id: Option<String>,
        _edge: FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        Err(Error::not_supported(
            "Windows has no system edge-back gesture".to_string(),
        ))
    }
}

/// The window a target's points are in, and its device pixels per point.
fn resolve(target: &GestureTarget) -> Result<(isize, f64), Error> {
    match target {
        GestureTarget::Window { window_id } => {
            let window = resolve_screenshot_window(window_id.as_deref())?;
            Ok((window.0 as isize, 1.0))
        }
        GestureTarget::Page { webtag, .. } => {
            let tag = lingxia_surface::WebTag::from(webtag.as_str());
            let handler = lingxia_webview::platform::windows::find_webview_handler(&tag)
                .ok_or_else(|| Error::internal(format!("no page window for {webtag}")))?;
            // A GPU page's window moves between host parents; its points are its own.
            let window = handler
                .content_window()
                .unwrap_or_else(|| handler.native_view().window);
            // A device frame shrinks the page to fit the screen, below the window's DPI.
            let scale = handler.content_scale().unwrap_or_else(|| {
                // SAFETY: reads a window's DPI.
                let dpi = unsafe { GetDpiForWindow(HWND(window as *mut _)) };
                if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 }
            });
            Ok((window, scale))
        }
    }
}

fn client_size(window: isize) -> (f64, f64) {
    let mut rect = RECT::default();
    // SAFETY: an out-parameter on the stack.
    let _ = unsafe { GetClientRect(HWND(window as *mut _), &mut rect) };
    (
        f64::from(rect.right - rect.left),
        f64::from(rect.bottom - rect.top),
    )
}

/// The largest visible page window (GPU page or WebView) under `window`, client pixels.
fn largest_page(window: isize) -> Option<(f64, f64)> {
    unsafe extern "system" fn visit(child: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the `Option` below, alive for the enumeration.
        let found = unsafe { &mut *(found.0 as *mut Option<(f64, f64)>) };
        let mut name = [0u16; 64];
        // SAFETY: a buffer of its stated length; reads of a live child.
        let (len, visible) = unsafe {
            (
                GetClassNameW(child, &mut name),
                IsWindowVisible(child).as_bool(),
            )
        };
        let class = String::from_utf16_lossy(&name[..len.max(0) as usize]);
        if visible && (class == "LingXiaGpuPage" || class.starts_with("Chrome_WidgetWin")) {
            let (w, h) = client_size(child.0 as isize);
            if found.is_none_or(|(fw, fh)| w * h > fw * fh) {
                *found = Some((w, h));
            }
        }
        true.into()
    }
    let mut found: Option<(f64, f64)> = None;
    // SAFETY: enumerates a live window's children with a callback that only reads them.
    unsafe {
        let _ = EnumChildWindows(
            Some(HWND(window as *mut _)),
            Some(visit),
            LPARAM(&mut found as *mut _ as isize),
        );
    }
    found
}

pub(super) fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: a buffer of its stated length.
    let len = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..len.max(0) as usize])
}

/// Who takes a press that reached `child` at its client point `client`, under host window
/// `host` through `base` (the host, or a popup it owns), and the point in its own points.
fn receiver_of(
    host: isize,
    base: isize,
    child: HWND,
    client: POINT,
) -> (Receiver, Option<[f64; 2]>) {
    let class = class_of(child);
    let pixels = (f64::from(client.x), f64::from(client.y));
    let dpi_scale = || {
        // SAFETY: reads a window's DPI.
        let dpi = unsafe { GetDpiForWindow(child) };
        if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 }
    };
    if class == "LingXiaGpuPage" {
        let page = lingxia_webview::platform::windows::list_content_webtags()
            .into_iter()
            .find_map(|tag| {
                let handler = lingxia_webview::platform::windows::find_webview_handler(&tag)?;
                (handler.content_window() == Some(child.0 as isize)).then_some((tag, handler))
            });
        if let Some((tag, handler)) = page {
            let scale = handler.content_scale().unwrap_or_else(dpi_scale);
            let local = Some([pixels.0 / scale, pixels.1 / scale]);
            let (app_id, _) = tag.extract_parts();
            return match tag.page_instance_id() {
                Some(instance) => (
                    Receiver::Page {
                        app_id,
                        page_instance_id: instance.to_string(),
                        label: "GPU page".into(),
                    },
                    local,
                ),
                None => (
                    Receiver::Other {
                        label: "a GPU view of no page".into(),
                    },
                    None,
                ),
            };
        }
        // A GPU page in a popup the host owns and no page registers: the feedback layer.
        if base != host {
            let scale = dpi_scale();
            return (
                Receiver::Feedback {
                    app_id: None,
                    label: "feedback layer".into(),
                },
                Some([pixels.0 / scale, pixels.1 / scale]),
            );
        }
        return (
            Receiver::Other {
                label: "a GPU view of no page".into(),
            },
            None,
        );
    }
    if class.starts_with("Chrome_WidgetWin") || class == "LingXiaWebViewSurface" {
        // A WebView page has no frame to place the point in: its page alone is the answer.
        let page = webview_page_of(child).and_then(|tag| {
            let instance = tag.page_instance_id()?.to_owned();
            Some((tag.extract_parts().0, instance))
        });
        return match page {
            Some((app_id, page_instance_id)) => (
                Receiver::Page {
                    app_id,
                    page_instance_id,
                    label: "WebView page".into(),
                },
                None,
            ),
            None => (
                Receiver::Other {
                    label: "a WebView of no page".into(),
                },
                None,
            ),
        };
    }
    if class == "#32770" || class_of(HWND(base as *mut _)) == "#32770" {
        return (
            Receiver::System {
                label: "system dialog".into(),
            },
            None,
        );
    }
    if child.0 as isize == host || base != host || class == "LingXiaWebViewParent" {
        return (Receiver::Chrome { label: class }, None);
    }
    (Receiver::Other { label: class }, None)
}

/// The front-most visible GPU page in a popup `host` owns that no page registers: the window
/// feedback layer, or a media preview over it.
fn feedback_popup(host: isize) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GW_OWNER, GetWindow};
    unsafe extern "system" fn visit(candidate: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the tuple below, alive for the enumeration.
        let (host, found) = unsafe { &mut *(found.0 as *mut (HWND, Option<HWND>)) };
        // SAFETY: reads of a live top-level window.
        let owned = unsafe {
            IsWindowVisible(candidate).as_bool()
                && GetWindow(candidate, GW_OWNER).is_ok_and(|owner| owner == *host)
        };
        if owned && class_of(candidate) == "LingXiaGpuPage" && !registered_page(candidate) {
            *found = Some(candidate);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found = (HWND(host as *mut _), None);
    // SAFETY: the callback only touches `found`, which outlives the call; top-level windows
    // enumerate top first.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    found.1
}

/// The page whose WebView window holds `window` (a WebView2 child, or the page's own window).
fn webview_page_of(window: HWND) -> Option<lingxia_surface::WebTag> {
    use windows::Win32::UI::WindowsAndMessaging::GetParent;
    let pages: Vec<(lingxia_surface::WebTag, isize)> =
        lingxia_webview::platform::windows::list_content_webtags()
            .into_iter()
            .filter_map(|tag| {
                let handler = lingxia_webview::platform::windows::find_webview_handler(&tag)?;
                Some((tag, handler.native_view().window))
            })
            .collect();
    let mut current = window;
    for _ in 0..16 {
        let mut holding = pages.iter().filter(|(_, page)| *page == current.0 as isize);
        if let Some((tag, _)) = holding.next() {
            // A parent several pages share names none of them.
            return holding.next().is_none().then(|| tag.clone());
        }
        // SAFETY: reads a live window's parent.
        current = unsafe { GetParent(current) }.ok()?;
    }
    None
}

/// Whether a page registers `window` as its content window.
fn registered_page(window: HWND) -> bool {
    lingxia_webview::platform::windows::list_content_webtags()
        .into_iter()
        .filter_map(|tag| lingxia_webview::platform::windows::find_webview_handler(&tag))
        .any(|handler| handler.content_window() == Some(window.0 as isize))
}

fn is_gpu_page(window: HWND) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: a buffer of its stated length.
    let len = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..len.max(0) as usize]) == "LingXiaGpuPage"
}

fn lparam(x: f64, y: f64) -> LPARAM {
    let (x, y) = (x.round() as i32, y.round() as i32);
    LPARAM((((y as u16) as isize) << 16) | ((x as u16) as isize))
}

fn post(window: isize, message: u32, wparam: usize, at: (f64, f64)) -> Result<(), Error> {
    // SAFETY: posts to a window handle; a stale one fails.
    unsafe {
        PostMessageW(
            Some(HWND(window as *mut _)),
            message,
            WPARAM(wparam),
            lparam(at.0, at.1),
        )
    }
    .map_err(|err| Error::internal(format!("PostMessageW failed: {err}")))
}

/// Scroll `held`'s window by fingers travelling `delta` window pixels in `phase` (0 began,
/// 1 changed, 2 ended, 3 momentum): its content follows them. `ctrl` holds Ctrl down. A window
/// that is not a GPU page reads it as the wheel.
fn scroll(held: &Held, phase: usize, delta: (f64, f64), ctrl: bool) -> Result<(), Error> {
    let at = client_point(held, held.anchor);
    if is_gpu_page(HWND(held.window as *mut _)) {
        let pack = |v: f64| usize::from(v.clamp(-32768.0, 32767.0) as i16 as u16);
        let modifiers = if ctrl { CTRL_BIT } else { 0 };
        let wparam = pack(delta.0) | (pack(delta.1) << 16) | (phase << 32) | (modifiers << 40);
        return post(held.window, scroll_message(), wparam, at);
    }
    // A wheel notch (120) scrolls about 100 pixels; a notch away from the user scrolls up,
    // as fingers moving down do.
    let units = |pixels: f64| (pixels * 1.2).round() as i32;
    let keys = if ctrl { MK_CONTROL } else { 0 };
    post_wheel(held, (units(-delta.0), units(delta.1)), keys)
}

/// Wheel messages at `held`'s anchor: `units` are horizontal (positive to the right) and
/// vertical (positive away from the user) wheel units, 120 a notch.
fn post_wheel(held: &Held, units: (i32, i32), keys: usize) -> Result<(), Error> {
    use windows::Win32::UI::WindowsAndMessaging::{WM_MOUSEHWHEEL, WM_MOUSEWHEEL};
    let at = client_point(held, held.anchor);
    let mut screen = POINT {
        x: at.0.round() as i32,
        y: at.1.round() as i32,
    };
    // SAFETY: maps a point of a live window.
    let _ = unsafe { ClientToScreen(HWND(held.window as *mut _), &mut screen) };
    let screen = (f64::from(screen.x), f64::from(screen.y));
    let word = |units: i32| (usize::from(units.clamp(-32768, 32767) as i16 as u16) << 16) | keys;
    if units.1 != 0 {
        post(held.window, WM_MOUSEWHEEL, word(units.1), screen)?;
    }
    if units.0 != 0 {
        post(held.window, WM_MOUSEHWHEEL, word(units.0), screen)?;
    }
    Ok(())
}

fn fling_velocity(shape: &GestureShape) -> (f64, f64) {
    let Ok(points) = shape.points() else {
        return (0.0, 0.0);
    };
    let [.., a, b] = points.as_slice() else {
        return (0.0, 0.0);
    };
    let dt = (b.at_ms - a.at_ms).max(1.0) / 1000.0;
    ((b.x - a.x) / dt, (b.y - a.y) / dt)
}

/// The momentum a precision touchpad's driver posts after a flick: per-frame deltas decaying
/// from the release velocity (target points per second), one per display refresh. A timer
/// sleep is no pacer here: Windows wakes it on a 15.6 ms tick, every other refresh.
async fn momentum(held: &Held, velocity: (f64, f64)) -> Result<u32, Error> {
    let held = *held;
    tokio::task::spawn_blocking(move || {
        use windows::Win32::Graphics::Dwm::DwmFlush;
        const FRAME: f64 = 1.0 / 60.0;
        let decay = 0.998f64.powf(FRAME * 1000.0);
        let (mut vx, mut vy) = (velocity.0 * held.scale, velocity.1 * held.scale);
        let (mut rx, mut ry) = (0.0, 0.0);
        let mut events = 0;
        while (vx * FRAME).hypot(vy * FRAME) >= 0.5 && events < 240 {
            rx += vx * FRAME;
            ry += vy * FRAME;
            let (dx, dy) = (rx.trunc(), ry.trunc());
            (rx, ry) = (rx - dx, ry - dy);
            scroll(&held, 3, (dx, dy), false)?;
            events += 1;
            vx *= decay;
            vy *= decay;
            // SAFETY: no arguments; waits for the compositor's next frame.
            if unsafe { DwmFlush() }.is_err() {
                std::thread::sleep(Duration::from_millis(16));
            }
        }
        Ok(events)
    })
    .await
    .map_err(|err| Error::internal(format!("momentum thread failed: {err}")))?
}

/// Point `at` (target points) in `held`'s window client pixels.
fn client_point(held: &Held, at: (f64, f64)) -> (f64, f64) {
    (
        held.origin.0 + at.0 * held.scale,
        held.origin.1 + at.1 * held.scale,
    )
}

/// The window under the gesture's first point, which takes the whole gesture.
fn begin(target: &GestureTarget, input: GestureInput, at: (f64, f64)) -> Result<Held, Error> {
    let (window, scale) = resolve(target)?;
    let (base, at_px) = popup_at(window, target, (at.0 * scale, at.1 * scale));
    let (child, _) = deepest_child_at(base, at_px);
    // The target's origin in the child's client space.
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: maps between two live windows.
    unsafe {
        let _ = ClientToScreen(HWND(window as *mut _), &mut origin);
        let _ = ScreenToClient(child, &mut origin);
    }
    Ok(Held {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        input,
        button: AppMouseButton::Left,
        window: child.0 as isize,
        origin: (f64::from(origin.x), f64::from(origin.y)),
        scale,
        // Touch reaches a non-GPU window as the mouse messages Windows promotes it to.
        touch: input == GestureInput::Touch && is_gpu_page(child),
        last: at,
        anchor: at,
        posted: (0.0, 0.0),
        scrolled: false,
        began: Instant::now(),
    })
}

/// A window point lands on what a press there would reach: a visible popup the window owns
/// (a sidebar peek, say) when one covers it, else the window itself. Other apps' windows do
/// not count: posted input reaches the app whatever lies above it. The point is returned in
/// the chosen window's client pixels.
fn popup_at(window: isize, target: &GestureTarget, at: (f64, f64)) -> (isize, (f64, f64)) {
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, WS_EX_TRANSPARENT,
    };
    unsafe extern "system" fn visit(candidate: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the tuple below, alive for the enumeration.
        let (host, screen, found) = unsafe { &mut *(found.0 as *mut (HWND, POINT, Option<HWND>)) };
        let mut rect = RECT::default();
        // SAFETY: reads of a live top-level window.
        let covers = unsafe {
            IsWindowVisible(candidate).as_bool()
                && GetWindowLongPtrW(candidate, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 == 0
                && GetWindow(candidate, GW_OWNER).is_ok_and(|owner| owner == *host)
                && GetWindowRect(candidate, &mut rect).is_ok()
        } && screen.x >= rect.left
            && screen.x < rect.right
            && screen.y >= rect.top
            && screen.y < rect.bottom;
        if covers {
            *found = Some(candidate);
            return BOOL(0);
        }
        BOOL(1)
    }
    if !matches!(target, GestureTarget::Window { .. }) {
        return (window, at);
    }
    let host = HWND(window as *mut _);
    let mut screen = POINT {
        x: at.0.round() as i32,
        y: at.1.round() as i32,
    };
    // SAFETY: maps a point of a live window.
    let _ = unsafe { ClientToScreen(host, &mut screen) };
    let mut found = (host, screen, None);
    // SAFETY: the callback only touches `found`, which outlives the call; top-level windows
    // enumerate top first.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    let Some(popup) = found.2 else {
        return (window, at);
    };
    let mut client = screen;
    // SAFETY: maps a point into a live window.
    let _ = unsafe { ScreenToClient(popup, &mut client) };
    (popup.0 as isize, (f64::from(client.x), f64::from(client.y)))
}

fn mouse_message(button: AppMouseButton, phase: usize) -> (u32, usize) {
    match phase {
        0 => (button_message(button, true), button_mk(button)),
        1 => (WM_MOUSEMOVE, button_mk(button)),
        _ => (button_message(button, false), 0),
    }
}

#[test]
fn a_middle_drag_sets_only_the_middle_bit_until_release() {
    use windows::Win32::UI::WindowsAndMessaging::{WM_MBUTTONDOWN, WM_MBUTTONUP};
    assert_eq!(
        [0, 1, 2].map(|phase| mouse_message(AppMouseButton::Middle, phase)),
        [
            (WM_MBUTTONDOWN, 0x10),
            (WM_MOUSEMOVE, 0x10),
            (WM_MBUTTONUP, 0)
        ]
    );
}

fn send(held: &Held, phase: usize, at: (f64, f64)) -> Result<(), Error> {
    let client = client_point(held, at);
    if held.touch {
        let wparam = phase | ((held.id as u32 as usize) << 8);
        return post(held.window, touch_message(), wparam, client);
    }
    let marker = lingxia_webview::platform::windows::SYNTHETIC_MOUSE_WPARAM_MARKER;
    let (message, buttons) = mouse_message(held.button, phase);
    post(held.window, message, buttons | marker, client)
}

/// A tap. Posted buttons get no double click from the system, so a second press is the
/// `WM_LBUTTONDBLCLK` Windows makes of two inside its double-click time, a third a plain down
/// again; touch counts its own.
async fn tap(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
    let (at, count) = request
        .shape
        .taps()
        .ok_or_else(|| Error::invalid_arg("not a tap"))?
        .map_err(Error::invalid_arg)?;
    if request.finger.is_some() || request.end != GestureEnd::Up {
        return Err(Error::invalid_arg("a tap starts and ends its own presses"));
    }
    let input = request.input.unwrap_or(GestureInput::Mouse);
    let state = begin(&request.target, input, (at[0], at[1]))?;
    if state.touch {
        return tap_as_presses(request, |press| Box::pin(perform(press))).await;
    }
    let marker = lingxia_webview::platform::windows::SYNTHETIC_MOUSE_WPARAM_MARKER;
    let client = client_point(&state, (at[0], at[1]));
    // Windows makes the double click only for a class that asks for it; others see two downs.
    // SAFETY: reads the class style of a live window.
    let doubles = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetClassLongPtrW(
            HWND(state.window as *mut _),
            windows::Win32::UI::WindowsAndMessaging::GCL_STYLE,
        )
    } as u32
        & windows::Win32::UI::WindowsAndMessaging::CS_DBLCLKS.0
        != 0;
    let started = Instant::now();
    for n in 0..count {
        if n > 0 {
            tokio::time::sleep(Duration::from_millis(TAP_GAP_MS)).await;
        }
        let down = if n == 1 && doubles {
            button_dblclk_message(request.button)
        } else {
            button_message(request.button, true)
        };
        post(
            state.window,
            down,
            button_mk(request.button) | marker,
            client,
        )?;
        post(
            state.window,
            button_message(request.button, false),
            marker,
            client,
        )?;
    }
    Ok(AppGestureResult {
        input,
        delivered: GestureDelivery::Window,
        events: count * 2,
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        finger: None,
    })
}

async fn perform(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
    if matches!(request.shape, GestureShape::Pinch { .. }) {
        return pinch(request).await;
    }
    if matches!(request.shape, GestureShape::Tap { .. }) {
        return Box::pin(tap(request)).await;
    }
    if matches!(request.shape, GestureShape::Wheel { .. }) {
        return wheel(request).await;
    }
    let points = request.shape.points().map_err(Error::invalid_arg)?;
    let held_input = match request.finger {
        Some(id) => Some(
            held()
                .get(&id)
                .map(|held| held.input)
                .ok_or_else(|| Error::invalid_arg(format!("finger {id} is not held")))?,
        ),
        None => None,
    };
    let input = held_input
        .or(request.input)
        .unwrap_or(GestureInput::Trackpad);
    if input == GestureInput::Mouse && request.end == GestureEnd::Cancel {
        return Err(Error::invalid_arg(
            "a mouse gesture cannot be cancelled; end it with up",
        ));
    }
    // A rejected continuation keeps its finger held.
    let continued = match request.finger {
        Some(id) => Some(
            held()
                .remove(&id)
                .ok_or_else(|| Error::invalid_arg(format!("finger {id} is not held")))?,
        ),
        None => None,
    };
    let mut state = match continued {
        Some(held) => held,
        None => {
            let first = points
                .first()
                .map(|p| (p.x, p.y))
                .ok_or_else(|| Error::invalid_arg("empty gesture"))?;
            let mut state = begin(&request.target, input, first)?;
            state.button = request.button;
            if input != GestureInput::Trackpad {
                send(&state, 0, first)?;
            }
            state
        }
    };
    let started = Instant::now();
    let mut events = u32::from(continued.is_none());
    for GesturePoint { x, y, at_ms } in points.into_iter().skip(usize::from(continued.is_none())) {
        let due = started + Duration::from_secs_f64(at_ms / 1000.0);
        tokio::time::sleep_until(due.into()).await;
        state.last = (x, y);
        if input == GestureInput::Trackpad {
            // Fingers on a trackpad scroll without moving the cursor: the content follows them.
            let travel = (
                ((x - state.anchor.0) * state.scale).round(),
                ((y - state.anchor.1) * state.scale).round(),
            );
            let delta = (travel.0 - state.posted.0, travel.1 - state.posted.1);
            if delta != (0.0, 0.0) {
                let phase = if state.scrolled { 1 } else { 0 };
                scroll(&state, phase, delta, false)?;
                state.posted = travel;
                state.scrolled = true;
                events += 1;
            }
            continue;
        }
        send(&state, 1, (x, y))?;
        events += 1;
    }
    let finger = match request.end {
        GestureEnd::Hold => {
            held().insert(state.id, state);
            Some(state.id)
        }
        // Fingers that rest and lift without scrolling press the trackpad: a click, held for
        // as long as they rested.
        GestureEnd::Up if input == GestureInput::Trackpad && !state.scrolled => {
            let marker = lingxia_webview::platform::windows::SYNTHETIC_MOUSE_WPARAM_MARKER;
            let at = client_point(&state, state.last);
            post(state.window, WM_LBUTTONDOWN, MK_LBUTTON | marker, at)?;
            tokio::time::sleep(state.began.elapsed()).await;
            post(state.window, WM_LBUTTONUP, marker, at)?;
            events += 2;
            None
        }
        end if input == GestureInput::Trackpad => {
            scroll(&state, 2, (0.0, 0.0), false)?;
            events += 1;
            if end == GestureEnd::Up && matches!(request.shape, GestureShape::Fling { .. }) {
                events += momentum(&state, fling_velocity(&request.shape)).await?;
            }
            None
        }
        end => {
            send(
                &state,
                if end == GestureEnd::Cancel { 3 } else { 2 },
                state.last,
            )?;
            events += 1;
            None
        }
    };
    Ok(AppGestureResult {
        input,
        delivered: if state.touch {
            GestureDelivery::View
        } else {
            GestureDelivery::Window
        },
        events,
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        finger,
    })
}

/// What a pinch or wheel request cannot ask for: to continue a held finger or stay down.
fn one_segment(request: &AppGestureRequest, what: &str) -> Result<(), Error> {
    if request.finger.is_some() {
        return Err(Error::invalid_arg(format!(
            "a {what} brings its own pointers; it cannot continue a held finger"
        )));
    }
    if request.end == GestureEnd::Hold {
        return Err(Error::invalid_arg(format!(
            "a {what} ends with up or cancel"
        )));
    }
    Ok(())
}

/// Two fingers through the page window's touch message; a mouse or a trackpad sends Ctrl +
/// wheel, which is how Windows delivers a precision touchpad's pinch.
async fn pinch(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
    one_segment(&request, "pinch")?;
    let GestureShape::Pinch {
        centre,
        pan,
        duration_ms,
        ..
    } = request.shape
    else {
        unreachable!("perform routes pinches here");
    };
    let [first, second] = request.shape.pinch_paths().map_err(Error::invalid_arg)?;
    let input = request.input.unwrap_or(GestureInput::Trackpad);
    let started = Instant::now();
    let mut events = 0;
    if input == GestureInput::Touch {
        let one = begin(&request.target, input, (centre[0], centre[1]))?;
        if !one.touch {
            return Err(Error::not_supported(
                "a touch pinch reaches GPU pages only".to_string(),
            ));
        }
        let two = Held {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            ..one
        };
        let fingers = [(one, &first), (two, &second)];
        for (finger, path) in &fingers {
            send(finger, 0, (path[0].x, path[0].y))?;
            events += 1;
        }
        for i in 1..first.len().min(second.len()) {
            let due = started + Duration::from_secs_f64(first[i].at_ms / 1000.0);
            tokio::time::sleep_until(due.into()).await;
            for (finger, path) in &fingers {
                send(finger, 1, (path[i].x, path[i].y))?;
                events += 1;
            }
        }
        let phase = if request.end == GestureEnd::Cancel {
            3
        } else {
            2
        };
        for (finger, path) in &fingers {
            let last = path[path.len() - 1];
            send(finger, phase, (last.x, last.y))?;
            events += 1;
        }
        return Ok(AppGestureResult {
            input,
            delivered: GestureDelivery::View,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        });
    }
    if request.end == GestureEnd::Cancel {
        return Err(Error::invalid_arg(
            "a wheel pinch cannot be cancelled; end it with up",
        ));
    }
    let scale = request
        .shape
        .pinch_scale()
        .ok_or_else(|| Error::invalid_arg("spans must be finite and positive"))?;
    // Away from the user zooms in, as Ctrl + wheel does in a browser.
    let total = scale.ln() / ZOOM_PER_NOTCH.ln() * WHEEL_DELTA;
    // A mouse turns whole notches; a touchpad sends small steps every frame.
    let count = if input == GestureInput::Mouse {
        (total.abs() / WHEEL_DELTA).ceil()
    } else {
        (duration_ms / FRAME_MS).ceil()
    };
    let count = count.max(1.0) as usize;
    let mut state = begin(&request.target, input, (centre[0], centre[1]))?;
    let mut posted = 0;
    for i in 1..=count {
        let t = i as f64 / count as f64;
        let due = started + Duration::from_secs_f64(duration_ms * t / 1000.0);
        tokio::time::sleep_until(due.into()).await;
        state.anchor = (centre[0] + pan[0] * t, centre[1] + pan[1] * t);
        let reached = (total * t).round() as i32;
        if reached != posted {
            post_wheel(&state, (0, reached - posted), MK_CONTROL)?;
            posted = reached;
            events += 1;
        }
    }
    Ok(AppGestureResult {
        input,
        delivered: GestureDelivery::Window,
        events,
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        finger: None,
    })
}

/// A mouse's notches as wheel messages, or a trackpad's phased scroll through the page
/// window's scroll message; `ctrl` holds Ctrl down throughout.
async fn wheel(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
    one_segment(&request, "wheel")?;
    if request.end == GestureEnd::Cancel {
        return Err(Error::invalid_arg("a wheel ends with up"));
    }
    let GestureShape::Wheel {
        at, ctrl, phased, ..
    } = request.shape
    else {
        unreachable!("perform routes wheels here");
    };
    let phased = match request.input {
        Some(GestureInput::Trackpad) => true,
        Some(GestureInput::Mouse) => false,
        Some(GestureInput::Touch) => {
            return Err(Error::invalid_arg(
                "a wheel comes from a mouse or a trackpad, not touch",
            ));
        }
        None => phased,
    };
    let input = if phased {
        GestureInput::Trackpad
    } else {
        GestureInput::Mouse
    };
    let steps = request.shape.wheel_steps().map_err(Error::invalid_arg)?;
    let mut state = begin(&request.target, input, (at[0], at[1]))?;
    let interval = if phased { FRAME_MS } else { 2.0 * FRAME_MS };
    let keys = if ctrl {
        MK_CONTROL | HELD_CTRL as usize
    } else {
        0
    };
    let started = Instant::now();
    let mut events = 0;
    let mut sum = (0.0, 0.0);
    let mut notched = (0, 0);
    for (i, [dx, dy]) in steps.into_iter().enumerate() {
        let due = started + Duration::from_secs_f64(i as f64 * interval / 1000.0);
        tokio::time::sleep_until(due.into()).await;
        sum = (sum.0 + dx, sum.1 + dy);
        if phased {
            // The fingers travel against the scroll: the content follows them.
            let travel = (
                (-sum.0 * state.scale).round(),
                (-sum.1 * state.scale).round(),
            );
            let delta = (travel.0 - state.posted.0, travel.1 - state.posted.1);
            scroll(&state, usize::from(i > 0), delta, ctrl)?;
            state.posted = travel;
        } else {
            // A notch toward the user scrolls down; a tilt right scrolls right.
            let units = |points: f64| (points / WHEEL_NOTCH * WHEEL_DELTA).round() as i32;
            let reached = (units(sum.0), units(-sum.1));
            post_wheel(&state, (reached.0 - notched.0, reached.1 - notched.1), keys)?;
            notched = reached;
        }
        events += 1;
    }
    if phased {
        scroll(&state, 2, (0.0, 0.0), ctrl)?;
        events += 1;
    }
    Ok(AppGestureResult {
        input,
        delivered: GestureDelivery::Window,
        events,
        duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        finger: None,
    })
}
