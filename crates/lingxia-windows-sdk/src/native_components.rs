//! Embedded native components for Windows - Input / Textarea.
//!
//! The page view mounts input/textarea components over the webview by sending
//! component messages
//! (`component.mount` / `component.update` / `component.unmount`, plus
//! `component.ready` and `page.scroll`) through the native-component bridge
//! channel. `lingxia-lxapp` routes those messages to the host registered by
//! [`install`]. This module owns component policy: it places a borderless
//! Win32 child over the webview content at the reported coverage rect, keeps
//! it aligned while the page scrolls or relays out, and emits component events
//! back to the page view and page-function bindings.
//!
//! Mirrors the manager contract of
//! `lingxia-sdk/apple/Sources/macOS/NativeComponents/MacNativeComponentManager.swift`:
//! a per-page component registry keyed by component id, document-space rects
//! converted to viewport space with a natively tracked scroll offset, a ready
//! handshake that queues events until the view handler is registered, and
//! graceful no-ops (log only) for component kinds this phase does not support
//! (picker is deferred).
//!
//! Threading: every Win32 mutation runs on the UI thread that owns the webview
//! window. WebView messages are delivered through the shared ingress workers,
//! so mutations are marshalled with `crate::window_host::post_to_window_thread`.
//! The state registry is guarded by a mutex that is never held across Win32
//! calls that can re-enter the window procedures, such as `SetWindowTextW`
//! causing `EN_CHANGE`.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use crate::window_host::{find_webview_content_window, post_to_window_thread};
#[cfg(feature = "webview")]
use lingxia_webview::WebViewController;
use lingxia_windows_contract::WindowsWebViewContentWindow;
use serde_json::{Value, json};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_WINDOW, CombineRgn, CreateFontW, CreateRectRgn,
    CreateRoundRectRgn, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject, FF_SWISS, GetStockObject,
    HBRUSH, HDC, HGDIOBJ, InvalidateRect, OUT_DEFAULT_PRECIS, RGN_AND, SetBkColor, SetTextColor,
    SetWindowRgn, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_PASSWORD, ES_WANTRETURN, GW_CHILD,
    WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW, WNDPROC,
};
use windows::core::{PCWSTR, w};

mod model;
mod text;

use model::*;
use text::*;

/// Events queued per component until the view sends `component.ready`.
const MAX_PENDING_EVENTS: usize = 8;

/// Registers this module as the process-wide native-component host.
pub(crate) fn install() {
    if !lxapp::register_native_component_host(Arc::new(ShellNativeComponentHost)) {
        log::warn!("a native-component host was already registered; Windows manager inactive");
    }
}
struct ShellNativeComponentHost;

impl lxapp::NativeComponentHost for ShellNativeComponentHost {
    fn on_page_visibility(&self, page_key: &str, visible: bool) {
        set_page_components_visible(page_key, visible);
    }

    fn on_component_message(&self, page: &lxapp::PageInstance, message_json: &str) {
        let message: Value = match serde_json::from_str(message_json) {
            Ok(message) => message,
            Err(err) => {
                log::warn!("invalid native-component message: {err}");
                return;
            }
        };
        let webtag = page.webtag();
        let context = PageContext {
            page_key: webtag.key().to_string(),
            appid: page.appid(),
            path: page.path(),
            instance_id: page.instance_id_string(),
        };
        let target = find_webview_content_window(&webtag);
        handle_message(context, target, &message);
    }

    fn on_page_destroyed(&self, page_key: &str) {
        teardown_page(page_key);
    }
}

#[derive(Clone)]
struct PageContext {
    page_key: String,
    appid: String,
    path: String,
    instance_id: String,
}

#[cfg(feature = "webview")]
impl PageContext {
    /// The instance the components were mounted in; a route can have several.
    fn page(&self) -> Option<lxapp::PageInstance> {
        lxapp::try_get(&self.appid)?.get_page_by_instance_id_str(&self.instance_id)
    }
}

struct ComponentEntry {
    context: PageContext,
    component_id: String,
    multiline: bool,
    parent: isize,
    container: isize,
    edit: isize,
    font: isize,
    doc_rect: DocRect,
    state: ComponentProps,
    last_value: String,
    ready: bool,
    pending: Vec<(String, Value)>,
}

/// Per-page view state: latest scroll offset (CSS px) and content-window
/// geometry, refreshed on every message that carries a target.
#[derive(Clone, Copy)]
struct PageView {
    scroll_x: f64,
    scroll_y: f64,
    target: WindowsWebViewContentWindow,
}

/// A page's overlays show only while it is its app's current page.
/// Derived live from the page stack on every layout pass. A cached flag
/// wedges as soon as any navigation path forgets to dispatch a lifecycle
/// event (the pause/resume hooks remain event-driven).
fn page_is_foreground(context: &PageContext) -> bool {
    lxapp::try_get(&context.appid)
        .and_then(|app| app.current_page().ok())
        .is_some_and(|current| current.instance_id_string() == context.instance_id)
}

static COMPONENTS: OnceLock<Mutex<HashMap<String, ComponentEntry>>> = OnceLock::new();
static CONTAINERS: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();
static PAGE_VIEWS: OnceLock<Mutex<HashMap<String, PageView>>> = OnceLock::new();
/// Component keys whose view handler announced `component.ready` (the
/// handshake may arrive before `component.mount`).
static READY_KEYS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
/// EDIT handles whose `EN_CHANGE` stems from a programmatic value sync;
/// those changes update the cache without echoing an `input` event.
static SUPPRESSED_EDITS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
/// Latest document rect for a component whose `component.update` arrived before
/// its `component.mount` finished registering (the mount runs on the UI thread,
/// which can be busy during page load, so an update can race ahead). The mount
/// applies the stashed rect instead of its own stale mount-time rect, so the
/// overlay lands at the element's settled position.
static PENDING_RECTS: OnceLock<Mutex<HashMap<String, DocRect>>> = OnceLock::new();

fn components() -> std::sync::MutexGuard<'static, HashMap<String, ComponentEntry>> {
    lock_registry(COMPONENTS.get_or_init(|| Mutex::new(HashMap::new())))
}

fn containers() -> std::sync::MutexGuard<'static, HashMap<isize, String>> {
    lock_registry(CONTAINERS.get_or_init(|| Mutex::new(HashMap::new())))
}

fn page_views() -> std::sync::MutexGuard<'static, HashMap<String, PageView>> {
    lock_registry(PAGE_VIEWS.get_or_init(|| Mutex::new(HashMap::new())))
}

fn ready_keys() -> std::sync::MutexGuard<'static, HashSet<String>> {
    lock_registry(READY_KEYS.get_or_init(|| Mutex::new(HashSet::new())))
}

fn suppressed_edits() -> std::sync::MutexGuard<'static, HashSet<isize>> {
    lock_registry(SUPPRESSED_EDITS.get_or_init(|| Mutex::new(HashSet::new())))
}

fn pending_rects() -> std::sync::MutexGuard<'static, HashMap<String, DocRect>> {
    lock_registry(PENDING_RECTS.get_or_init(|| Mutex::new(HashMap::new())))
}

fn lock_registry<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // The registries hold no invariants that poisoning can break.
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn component_key(page_key: &str, component_id: &str) -> String {
    format!("{page_key}\u{1}{component_id}")
}

// ---------------------------------------------------------------------------
// Message dispatch
// ---------------------------------------------------------------------------

fn handle_message(
    context: PageContext,
    target: Option<WindowsWebViewContentWindow>,
    message: &Value,
) {
    let Some(action) = message.get("action").and_then(Value::as_str) else {
        log::debug!("native-component message without action; ignoring");
        return;
    };

    if let Some(target) = target {
        let mut views = page_views();
        let view = views.entry(context.page_key.clone()).or_insert(PageView {
            scroll_x: 0.0,
            scroll_y: 0.0,
            target,
        });
        view.target = target;
    }

    match action {
        "component.mount" => handle_mount(&context, message),
        "component.update" => handle_update(&context, message),
        "component.unmount" => handle_unmount(&context, message),
        "component.ready" => handle_ready(&context, message),
        "component.focus" => handle_focus_action(&context, message, true),
        "component.blur" => handle_focus_action(&context, message, false),
        "page.scroll" => handle_page_scroll(&context, message),
        other => {
            // Unknown actions (e.g. component kinds outside this phase) must
            // never break the page; they are logged and dropped.
            log::debug!("unsupported native-component action '{other}'; ignoring");
        }
    }
}

fn message_component_id(message: &Value) -> Option<String> {
    message
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

fn handle_mount(context: &PageContext, message: &Value) {
    let Some(component_id) = message_component_id(message) else {
        return;
    };
    let multiline = match message.get("type").and_then(Value::as_str) {
        Some("input.native") => false,
        Some("textarea.native") => true,
        Some(other) => {
            log::info!("native component type '{other}' is not supported on Windows yet; ignoring");
            return;
        }
        None => return,
    };
    let Some(doc_rect) = parse_rect(message.get("rect")) else {
        log::warn!("component.mount without rect for {component_id}; ignoring");
        return;
    };
    let mut props = parse_props(message.get("props"));
    if props.corner_radius.is_none() {
        props.corner_radius = corner_radius_value(message.get("cornerRadius"));
    }

    let Some(parent) = parent_window_for_page(&context.page_key) else {
        log::warn!(
            "no webview window for page {}; dropping mount of {component_id}",
            context.page_key
        );
        return;
    };

    let context = context.clone();
    run_on_window_thread(parent, move || {
        mount_on_ui(context, component_id, multiline, parent, doc_rect, props);
    });
}

fn handle_update(context: &PageContext, message: &Value) {
    let Some(component_id) = message_component_id(message) else {
        return;
    };
    let key = component_key(&context.page_key, &component_id);

    let doc_rect = parse_rect(message.get("rect"));
    let mut props = message.get("props").map(|raw| parse_props(Some(raw)));
    // Geometry-only updates carry the measured radius at the top level.
    if let Some(radius) = corner_radius_value(message.get("cornerRadius")) {
        let merged = props.get_or_insert_with(ComponentProps::default);
        merged.corner_radius.get_or_insert(radius);
    }

    let Some(parent) = components().get(&key).map(|entry| entry.parent) else {
        // The mount hasn't registered yet — its UI-thread closure is still
        // queued (the thread is busy during page load). Stash the latest rect so
        // the mount applies it instead of its stale mount-time rect, otherwise
        // the overlay lands at the position the element had mid-load.
        if let Some(rect) = doc_rect {
            pending_rects().insert(key, rect);
        }
        log::debug!("component.update for unmounted component {component_id}; stashed rect");
        return;
    };

    // Record the latest rect eagerly, off the UI thread: the posted layout pass
    // can run late or coalesce while the UI thread is busy with page load, and
    // the next apply_layout that runs must see where the element settled.
    if let Some(rect) = doc_rect
        && let Some(entry) = components().get_mut(&key)
    {
        entry.doc_rect = rect;
    }

    run_on_window_thread(parent, move || {
        {
            let mut components = components();
            let Some(entry) = components.get_mut(&key) else {
                return;
            };
            if let Some(rect) = doc_rect {
                entry.doc_rect = rect;
            }
        }
        if let Some(props) = props {
            apply_edit_props(&key, &props);
        }
        apply_layout(&key);
    });
}

fn handle_unmount(context: &PageContext, message: &Value) {
    let Some(component_id) = message_component_id(message) else {
        return;
    };
    let key = component_key(&context.page_key, &component_id);
    ready_keys().remove(&key);
    let Some(parent) = components().get(&key).map(|entry| entry.parent) else {
        return;
    };
    run_on_window_thread(parent, move || {
        destroy_component(&key);
    });
}

fn handle_ready(context: &PageContext, message: &Value) {
    let Some(component_id) = message_component_id(message) else {
        return;
    };
    let key = component_key(&context.page_key, &component_id);
    ready_keys().insert(key.clone());

    let pending = {
        let mut components = components();
        let Some(entry) = components.get_mut(&key) else {
            return;
        };
        entry.ready = true;
        std::mem::take(&mut entry.pending)
    };
    for (event, detail) in pending {
        emit_event(&key, &event, detail);
    }
}

fn handle_focus_action(context: &PageContext, message: &Value, focus: bool) {
    let Some(component_id) = message_component_id(message) else {
        return;
    };
    let key = component_key(&context.page_key, &component_id);
    let Some(parent) = components().get(&key).map(|entry| entry.parent) else {
        return;
    };
    run_on_window_thread(parent, move || {
        let (edit, parent) = {
            let components = components();
            let Some(entry) = components.get(&key) else {
                return;
            };
            (entry.edit, entry.parent)
        };
        set_edit_focus_with_parent(edit, parent, focus);
    });
}

fn handle_page_scroll(context: &PageContext, message: &Value) {
    let x = message.get("x").and_then(Value::as_f64).unwrap_or(0.0);
    let y = message.get("y").and_then(Value::as_f64).unwrap_or(0.0);
    {
        let mut views = page_views();
        let Some(view) = views.get_mut(&context.page_key) else {
            return;
        };
        if view.scroll_x == x && view.scroll_y == y {
            return;
        }
        view.scroll_x = x;
        view.scroll_y = y;
    }

    let Some(parent) = parent_window_for_page(&context.page_key) else {
        return;
    };
    let page_key = context.page_key.clone();
    run_on_window_thread(parent, move || {
        let keys: Vec<String> = components()
            .iter()
            .filter(|(_, entry)| entry.context.page_key == page_key)
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            apply_layout(&key);
        }
    });
}

/// Hides or re-shows every component of `page_key` when it leaves or
/// re-enters the foreground (page navigation).
fn set_page_components_visible(page_key: &str, visible: bool) {
    let targets: Vec<(String, isize)> = components()
        .iter()
        .filter(|(_, entry)| entry.context.page_key == page_key)
        .map(|(key, entry)| (key.clone(), entry.parent))
        .collect();
    for (key, parent) in targets {
        run_on_window_thread(parent, move || apply_component_visibility(&key, visible));
    }
}

/// Applies one component's page-visibility change on its UI thread.
fn apply_component_visibility(key: &str, visible: bool) {
    if visible {
        apply_layout(key);
        return;
    }
    let Some((container, edit, parent)) = components()
        .get(key)
        .map(|entry| (entry.container, entry.edit, entry.parent))
    else {
        return;
    };
    set_edit_focus_with_parent(edit, parent, false);
    unsafe {
        let _ = WindowsAndMessaging::ShowWindow(
            HWND(container as *mut _),
            WindowsAndMessaging::SW_HIDE,
        );
    }
}

/// Destroys every component mounted by `page_key` and drops its view state.
fn teardown_page(page_key: &str) {
    page_views().remove(page_key);
    {
        let mut ready = ready_keys();
        ready.retain(|key| {
            !key.starts_with(page_key) || !key[page_key.len()..].starts_with('\u{1}')
        });
    }
    {
        let mut pending = pending_rects();
        pending.retain(|key, _| {
            !key.starts_with(page_key) || !key[page_key.len()..].starts_with('\u{1}')
        });
    }
    let targets: Vec<(String, isize)> = components()
        .iter()
        .filter(|(_, entry)| entry.context.page_key == page_key)
        .map(|(key, entry)| (key.clone(), entry.parent))
        .collect();
    for (key, parent) in targets {
        let posted = is_window(parent) && {
            let key = key.clone();
            run_on_window_thread(parent, move || destroy_component(&key))
        };
        if !posted {
            // Window (and its children) are already gone; purge bookkeeping.
            purge_component_state(&key);
        }
    }
}

fn parent_window_for_page(page_key: &str) -> Option<isize> {
    page_views()
        .get(page_key)
        .map(|view| view.target.window)
        .filter(|window| is_window(*window))
}

/// Runs `callback` on the UI thread that owns `window`: directly when the
/// caller is already on it, otherwise marshalled through the window's message
/// queue. Inbound component messages normally arrive through ingress workers.
/// Returns `false` when the window is gone and the callback was dropped.
fn run_on_window_thread(window: isize, callback: impl FnOnce() + Send + 'static) -> bool {
    let hwnd = HWND(window as *mut _);
    let owner = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
    if owner != 0 && owner == unsafe { GetCurrentThreadId() } {
        callback();
        return true;
    }
    post_to_window_thread(window, Box::new(callback))
}

fn is_window(window: isize) -> bool {
    unsafe { WindowsAndMessaging::IsWindow(Some(HWND(window as *mut _))).as_bool() }
}

// ---------------------------------------------------------------------------
// Window creation / layout / props (UI thread only)
// ---------------------------------------------------------------------------

fn mount_on_ui(
    context: PageContext,
    component_id: String,
    multiline: bool,
    parent: isize,
    doc_rect: DocRect,
    props: ComponentProps,
) {
    let key = component_key(&context.page_key, &component_id);
    // An update can race ahead of this (UI-thread) mount and stash the element's
    // latest rect; prefer it over our mount-time rect so the overlay lands where
    // the element actually settled rather than where it was mid page-load.
    let doc_rect = pending_rects().remove(&key).unwrap_or(doc_rect);
    // Remount of a live id replaces the previous control.
    destroy_component(&key);

    if !is_window(parent) {
        return;
    }
    let Some(container) = create_container(parent, &component_id) else {
        return;
    };

    mount_edit_on_ui(
        context,
        component_id,
        multiline,
        parent,
        container,
        doc_rect,
        props,
    );
}

/// Creates the (hidden) component container as a child of the webview
/// window; `apply_layout` positions and shows it.
fn create_container(parent: isize, component_id: &str) -> Option<HWND> {
    let container_style = WINDOW_STYLE(
        WindowsAndMessaging::WS_CHILD.0
            | WindowsAndMessaging::WS_CLIPCHILDREN.0
            | WindowsAndMessaging::WS_CLIPSIBLINGS.0,
    );
    let container = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            container_class(),
            PCWSTR::null(),
            container_style,
            0,
            0,
            16,
            16,
            Some(HWND(parent as *mut _)),
            None,
            GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            None,
        )
    };
    match container {
        Ok(container) => {
            crate::opaque_child::make_opaque(container);
            Some(container)
        }
        Err(_) => {
            log::warn!("failed to create native-component container for {component_id}");
            None
        }
    }
}

/// Registers (once) and returns the container window class. The container
/// receives the EDIT's `WM_COMMAND` notifications and colors its text.
fn container_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(container_proc),
            hInstance: unsafe { GetModuleHandleW(None) }
                .map(|module| HINSTANCE(module.0))
                .unwrap_or_default(),
            lpszClassName: w!("LingXiaNativeComponentHost"),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as *mut _),
            ..Default::default()
        };
        unsafe {
            WindowsAndMessaging::RegisterClassW(&class);
        }
    });
    w!("LingXiaNativeComponentHost")
}

/// Repositions a component's container over the webview content from its
/// document rect, the page scroll offset, and the content-window geometry;
/// clips it to the content area (chrome regions stay clean) and to the
/// element's measured corner radius, and keeps it above the WebView2 child
/// windows.
fn apply_layout(key: &str) {
    let (container, edit, doc_rect, context, font_size, multiline, corner_radius) = {
        let components = components();
        let Some(entry) = components.get(key) else {
            return;
        };
        (
            entry.container,
            entry.edit,
            entry.doc_rect,
            entry.context.clone(),
            entry.state.font_size.unwrap_or(DEFAULT_FONT_SIZE),
            entry.multiline,
            entry.state.corner_radius.unwrap_or(0.0),
        )
    };
    let Some(view) = page_views().get(&context.page_key).copied() else {
        return;
    };
    let container_hwnd = HWND(container as *mut _);
    if !page_is_foreground(&context) {
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(container_hwnd, WindowsAndMessaging::SW_HIDE);
        }
        return;
    }

    let target = view.target;
    let scale = if target.scale > 0.0 {
        target.scale
    } else {
        1.0
    };

    let (x, y, width, height) = (
        ((doc_rect.x - view.scroll_x) * scale).round() as i32 + target.content_left,
        ((doc_rect.y - view.scroll_y) * scale).round() as i32 + target.content_top,
        (doc_rect.width * scale).round().max(0.0) as i32,
        (doc_rect.height * scale).round().max(0.0) as i32,
    );

    let content_right = target.content_left + target.content_width;
    let content_bottom = target.content_top + target.content_height;
    let visible_left = x.max(target.content_left);
    let visible_top = y.max(target.content_top);
    let visible_right = (x + width).min(content_right);
    let visible_bottom = (y + height).min(content_bottom);

    if width <= 0 || height <= 0 || visible_right <= visible_left || visible_bottom <= visible_top {
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(container_hwnd, WindowsAndMessaging::SW_HIDE);
        }
        return;
    }

    unsafe {
        let _ = WindowsAndMessaging::MoveWindow(container_hwnd, x, y, width, height, true);
        // Clip to the content area when the component pokes out of it
        // (scrolled partially under the chrome), and round the corners to
        // the element's measured border-radius. Both clips compose into
        // one region.
        let radius = (corner_radius * scale).round() as i32;
        let fully_visible = visible_left == x
            && visible_top == y
            && visible_right == x + width
            && visible_bottom == y + height;
        if fully_visible && radius <= 0 {
            SetWindowRgn(container_hwnd, None, true);
        } else {
            let region = if radius > 0 {
                // End coordinates are exclusive, hence the +1.
                CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2)
            } else {
                CreateRectRgn(0, 0, width, height)
            };
            if !fully_visible {
                let clip = CreateRectRgn(
                    visible_left - x,
                    visible_top - y,
                    visible_right - x,
                    visible_bottom - y,
                );
                let _ = CombineRgn(Some(region), Some(region), Some(clip), RGN_AND);
                let _ = DeleteObject(HGDIOBJ(clip.0));
            }
            // The system owns the region after SetWindowRgn succeeds.
            if SetWindowRgn(container_hwnd, Some(region), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
        }
        let _ = WindowsAndMessaging::ShowWindow(container_hwnd, WindowsAndMessaging::SW_SHOWNA);
        let _ = WindowsAndMessaging::SetWindowPos(
            container_hwnd,
            Some(WindowsAndMessaging::HWND_TOP),
            0,
            0,
            0,
            0,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_NOOWNERZORDER,
        );

        // Lay the EDIT out inside the container: multiline fills it (with a
        // small inset); single-line is vertically centered on its font.
        let pad_x = (EDIT_PADDING_X * scale).round() as i32;
        let edit_hwnd = HWND(edit as *mut _);
        if multiline {
            let pad_y = (EDIT_PADDING_Y * scale).round() as i32;
            let _ = WindowsAndMessaging::MoveWindow(
                edit_hwnd,
                pad_x,
                pad_y,
                (width - pad_x * 2).max(8),
                (height - pad_y * 2).max(8),
                true,
            );
        } else {
            let font_px = (font_size * scale).round() as i32;
            let edit_height = ((font_px as f64) * 1.45).round() as i32;
            let edit_height = edit_height.clamp(8, height.max(8));
            let edit_y = ((height - edit_height) / 2).max(0);
            let _ = WindowsAndMessaging::MoveWindow(
                edit_hwnd,
                pad_x,
                edit_y,
                (width - pad_x * 2).max(8),
                edit_height,
                true,
            );
        }
    }
}

/// Destroys a component's windows and removes all its bookkeeping. Runs on
/// the owning UI thread (window destruction requirement).
fn destroy_component(key: &str) {
    let Some((container, font)) = components()
        .get(key)
        .map(|entry| (entry.container, entry.font))
    else {
        return;
    };
    unsafe {
        // Destroys the EDIT child too; WM_NCDESTROY unsubclasses it and the
        // container removes itself from the lookup map.
        if container != 0 {
            let _ = WindowsAndMessaging::DestroyWindow(HWND(container as *mut _));
        }
        if font != 0 {
            let _ = DeleteObject(HGDIOBJ(font as *mut _));
        }
    }
    purge_component_state(key);
}

fn purge_component_state(key: &str) {
    let entry = components().remove(key);
    if let Some(entry) = entry {
        containers().remove(&entry.container);
        suppressed_edits().remove(&entry.edit);
    }
    ready_keys().remove(key);
}

// ---------------------------------------------------------------------------
// Events back to the page
// ---------------------------------------------------------------------------

/// Emits a component event to the page: queued until the view announces
/// `component.ready`, then delivered to the view's component handler.
fn emit_event(key: &str, event: &str, detail: Value) {
    let snapshot = {
        let mut components = components();
        let Some(entry) = components.get_mut(key) else {
            return;
        };
        if !entry.ready {
            if entry.pending.len() >= MAX_PENDING_EVENTS {
                entry.pending.remove(0);
            }
            entry.pending.push((event.to_string(), detail));
            return;
        }
        (entry.context.clone(), entry.component_id.clone())
    };
    let (context, component_id) = snapshot;
    let event = event.to_string();

    // Hop off the UI thread: posting to the view dispatches a synchronous
    // command to this very webview's UI thread, which would self-deadlock.
    let spawned = std::thread::Builder::new()
        .name(format!("lingxia-nc-event-{}", component_id))
        .spawn(move || {
            deliver_event(&context, &component_id, &event, detail);
        });
    if let Err(err) = spawned {
        log::warn!("failed to spawn native-component event thread: {err}");
    }
}

fn deliver_event(context: &PageContext, component_id: &str, event: &str, detail: Value) {
    #[cfg(feature = "webview")]
    {
        let payload = json!({
            "action": "component.event",
            "id": component_id,
            "componentId": component_id,
            "event": event,
            "detail": detail,
            "pageId": format!("{}:{}", context.appid, context.path),
        });

        // The view's registered component handler drives the DOM events the
        // page sees (input/focus/blur/confirm).
        let view_message = json!({
            "type": "event",
            "name": "nativecomponent",
            "payload": payload,
        })
        .to_string();
        if let Some(page) = context.page()
            && let Some(webview) = page.webview()
            && let Err(err) = webview.post_message(&view_message)
        {
            log::debug!("failed to post native-component event to view: {err}");
        }
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (&context.path, component_id, event, detail);
    }
}

// ---------------------------------------------------------------------------
// Window procedures (UI thread)
// ---------------------------------------------------------------------------

fn component_key_for_container(container: HWND) -> Option<String> {
    containers().get(&(container.0 as isize)).cloned()
}

unsafe extern "system" fn container_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WindowsAndMessaging::WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xffff) as u32;
            match code {
                EN_CHANGE => on_edit_changed(hwnd),
                EN_SETFOCUS => on_edit_focus_changed(hwnd, true),
                EN_KILLFOCUS => on_edit_focus_changed(hwnd, false),
                _ => {}
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_CTLCOLOREDIT | WindowsAndMessaging::WM_CTLCOLORSTATIC => {
            let color = component_key_for_container(hwnd)
                .and_then(|key| {
                    let components = components();
                    components
                        .get(&key)
                        .and_then(|entry| entry.state.text_color)
                })
                .unwrap_or(DEFAULT_TEXT_COLOR);
            let hdc = HDC(wparam.0 as *mut _);
            unsafe {
                SetTextColor(hdc, COLORREF(color));
                SetBkColor(hdc, COLORREF(0x00ff_ffff));
                LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
            }
        }
        // Clicks on the container padding focus the inner EDIT.
        WindowsAndMessaging::WM_LBUTTONDOWN => {
            unsafe {
                if let Ok(edit) = WindowsAndMessaging::GetWindow(hwnd, GW_CHILD) {
                    let _ = SetFocus(Some(edit));
                }
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_NCDESTROY => {
            containers().remove(&(hwnd.0 as isize));
            unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
