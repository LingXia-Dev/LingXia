//! NAPI marshalling for GPU pages. Rust owns each page's `ViewHost` and XComponent
//! node; ArkTS owns the `GpuPage` component (a `ContentSlot` plus chrome) by token.
use crate::gpu_page::{self, AutomationReply, Creation, NativeFactory, NativePage, Token};
use lingxia_view_harmony::lingxia_view::platform::{DeviceFacts, HostChrome};
use lingxia_view_harmony::lingxia_view::session::host::{Failure, TransitionEvent};
use lingxia_view_harmony::lingxia_view::session::lifecycle::ConnectionTicket;
use lingxia_view_harmony::{Clipboard, Contents, Page, Shell};
use lxapp::{GpuViewGeneration, PageInstance};
use napi_derive_ohos::napi;
use napi_ohos::bindgen_prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(feature = "standard")]
#[path = "overlay.rs"]
mod overlay;

thread_local! {
    /// Main thread only: every page call is posted there.
    static PAGES: RefCell<HashMap<Token, Page>> = RefCell::new(HashMap::new());
}

pub(super) fn overlays_foreground_changed(foreground: bool) {
    #[cfg(feature = "standard")]
    overlay::foreground_changed(foreground);
    #[cfg(not(feature = "standard"))]
    let _ = foreground;
}

/// Memory pressure closes kept overlays without scheduling a replacement.
pub(super) fn release_overlays() {
    #[cfg(feature = "standard")]
    overlay::release();
}

fn with_page<T>(token: Token, work: impl FnOnce(&Page) -> T) -> Option<T> {
    PAGES.with(|pages| pages.borrow().get(&token).map(work))
}

fn on_page(token: Token, work: impl FnOnce(&Page) + Send + 'static) {
    lingxia_view_harmony::post_main(Box::new(move || {
        with_page(token, work);
    }));
}

pub(crate) fn broadcast_time_changed() {
    lingxia_view_harmony::post_main(Box::new(|| {
        PAGES.with(|pages| {
            for page in pages.borrow().values() {
                page.with_host(|host| host.time_changed());
            }
        });
    }));
}

/// `GpuPages.event(token, kind, payload)` on the ArkTS side.
fn arkts(token: Token, kind: &str, payload: &str) {
    arkts_called(token, kind, payload);
}

/// As [`arkts`], for a call that is answered; false when it was not made.
fn arkts_called(token: Token, kind: &str, payload: &str) -> bool {
    let token = token.to_string();
    let called = lingxia_messaging::arkts::call_arkts("gpuPageEvent", &[&token, kind, payload]);
    if let Err(error) = &called {
        log::warn!(target: "lingxia_view", "GPU page {token} {kind}: {error}");
    }
    called.is_ok()
}

/// Automation touches for GPU pages, by webtag; WebView pages have no driver here.
struct Gestures;

/// Held automation fingers: pointer id to the page it is down on.
static HELD: std::sync::Mutex<std::collections::BTreeMap<u64, i64>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
/// Automation pointer ids start far above ArkUI's own, so they never share one with a real touch.
static NEXT_FINGER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1 << 32);

impl lingxia_platform::harmony::GestureDriver for Gestures {
    fn perform(
        &self,
        app_id: &str,
        webtag: &str,
        paths: &[Vec<lingxia_platform::traits::gesture::GesturePoint>],
        end: lingxia_platform::traits::gesture::GestureEnd,
        finger: Option<u64>,
    ) -> std::result::Result<(u32, Option<u64>), String> {
        use lingxia_platform::traits::gesture::GestureEnd;
        use lingxia_view_harmony::{InjectedFinger, TouchEnd};
        if (finger.is_some() || end == GestureEnd::Hold) && paths.len() != 1 {
            return Err("a held finger is one path".into());
        }
        let held = || HELD.lock().unwrap_or_else(|p| p.into_inner());
        let (token, ids) = match finger {
            Some(finger) => (
                held()
                    .remove(&finger)
                    .ok_or_else(|| format!("finger {finger} is not held"))?,
                vec![finger],
            ),
            None => (
                gpu_token(app_id, webtag)?,
                paths
                    .iter()
                    .map(|_| NEXT_FINGER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    .collect(),
            ),
        };
        let points: Vec<Vec<[f64; 3]>> = paths
            .iter()
            .map(|path| path.iter().map(|p| [p.x, p.y, p.at_ms]).collect())
            .collect();
        let fingers: Vec<InjectedFinger> = points
            .iter()
            .zip(&ids)
            .map(|(points, &id)| InjectedFinger {
                id,
                points,
                continued: finger.is_some(),
            })
            .collect();
        let end = match end {
            GestureEnd::Up => TouchEnd::Up,
            GestureEnd::Cancel => TouchEnd::Cancel,
            GestureEnd::Hold => TouchEnd::Hold,
        };
        let events = lingxia_view_harmony::inject(token, &fingers, end)?;
        let kept = (end == TouchEnd::Hold).then(|| {
            held().insert(ids[0], token);
            ids[0]
        });
        Ok((events, kept))
    }

    fn wheel(
        &self,
        app_id: &str,
        webtag: &str,
        at: [f64; 2],
        steps: &[[f64; 2]],
        ctrl: bool,
        phased: bool,
    ) -> std::result::Result<u32, String> {
        lingxia_view_harmony::inject_wheel(gpu_token(app_id, webtag)?, at, steps, ctrl, phased)
    }

    fn viewport(&self, app_id: &str, webtag: &str) -> std::result::Result<[f64; 4], String> {
        lingxia_view_harmony::page_viewport(gpu_token(app_id, webtag)?)
            .ok_or_else(|| "page is not active".into())
    }
}

fn gpu_token(app_id: &str, webtag: &str) -> std::result::Result<i64, String> {
    let page = lxapp::find_page_by_webtag(app_id, webtag)
        .ok_or_else(|| format!("no page {webtag} in {app_id}"))?;
    match token_of(&page) {
        0 => Err("gestures reach GPU pages only on HarmonyOS".into()),
        token => Ok(token),
    }
}

/// Register the factory and the main-thread dispatcher; `lingxia_init` calls it once.
pub(super) fn install(env: &Env, data_dir: &str) {
    // SAFETY: `lingxia_init` runs on the main thread with its live env.
    if let Err(error) = unsafe { lingxia_view_harmony::install_main_thread(env.raw()) } {
        log::error!(target: "lingxia_view", "GPU pages unavailable: {error}");
        return;
    }
    lingxia_view_harmony::lingxia_view::renderer::sentinel::install(Box::new(
        lingxia_view_harmony::lingxia_view::renderer::sentinel::FileStore(
            std::path::Path::new(data_dir).join("lingxia-gpu-sentinel"),
        ),
    ));
    lingxia_view_harmony::lingxia_view::renderer::glass_gate::install(Box::new(
        lingxia_view_harmony::lingxia_view::renderer::sentinel::FileStore(
            std::path::Path::new(data_dir).join("lingxia-glass"),
        ),
    ));
    lingxia_platform::harmony::set_gesture_driver(Arc::new(Gestures));
    #[cfg(feature = "standard")]
    overlay::install();
    if lxapp::register_gpu_page_view_factory(Arc::new(gpu_page::Binding(Arc::new(Factory))))
        .is_err()
    {
        log::warn!("GPU page factory already registered");
    }
}

struct Bridge;

impl Shell for Bridge {
    fn loaded(&self, token: i64) {
        arkts(token, "loaded", "");
    }
    fn presented(&self, token: i64, connection: u64) {
        gpu_page::presented(token, connection);
    }
    fn logic(
        &self,
        token: i64,
        connection: u64,
        messages: Vec<lingxia_view_harmony::lingxia_view::session::logic::ToLogic>,
    ) {
        #[cfg(feature = "standard")]
        if let Some(logic) = overlay::logic_of(token) {
            return logic(messages);
        }
        gpu_page::view_events(token, connection, messages);
    }
    fn state(
        &self,
        token: i64,
        connection: u64,
        signal: lingxia_view_harmony::lingxia_view::session::state::StateSignal,
    ) {
        gpu_page::state_signal(token, connection, gpu_page::state::from_view(signal));
    }
    fn restart(&self, token: i64, connection: u64) -> bool {
        gpu_page::restart(token, connection)
    }
    fn recovery(&self, token: i64, failure: Option<&Failure>) {
        use lingxia_view_harmony::lingxia_view::session::host::{RecoveryAction, RecoveryMessage};
        if let Some(failure) = failure {
            gpu_page::failed(token, &failure.error);
        }
        // Message and action as indices into the shell's strings, as Android's panel reads them.
        let payload = failure
            .map(|f| {
                serde_json::json!({
                    "error": f.error,
                    "retained": f.retained,
                    "message": f.message.code(),
                    "action": RecoveryAction::code(f.action),
                    "back": gpu_page::can_go_back(token),
                    "detail": f.detail.as_deref().unwrap_or_default(),
                })
                .to_string()
            })
            .unwrap_or_default();
        arkts(token, "recovery", &payload);
        if failure.is_some_and(|f| f.message != RecoveryMessage::SlowLoad)
            && let Some(page) = gpu_page::page_of_any(token)
        {
            lxapp::home_failed_to_render(&page);
        }
    }
    fn frame_gap(&self, token: i64, owed_ms: u64) {
        gpu_page::frame_gap(token, owed_ms);
    }
    fn blank_shown(&self, token: i64, blank_ms: u64) {
        gpu_page::blank_shown(token, blank_ms);
    }
    fn revealed(&self, token: i64, hold_surface: bool) {
        arkts(
            token,
            "revealed",
            if hold_surface { "true" } else { "false" },
        );
    }
    fn uncover(&self, token: i64) {
        arkts(token, "uncover", "");
    }
    fn load_image(
        &self,
        token: i64,
        source: String,
        done: Box<dyn FnOnce(std::result::Result<Vec<u8>, String>) + Send>,
    ) -> Box<dyn Send> {
        Box::new(gpu_page::load_image(token, source, done))
    }
    fn video_url(&self, token: i64, source: &str) -> std::result::Result<String, String> {
        gpu_page::video_url(token, source)
    }
    fn write_picture(
        &self,
        token: i64,
        bytes: &[u8],
        extension: &str,
    ) -> std::result::Result<String, String> {
        gpu_page::write_picture(token, bytes, extension)
    }
    fn feedback(&self, token: i64, ring: bool, shape: &[f32], color: u32, width: f32) {
        let payload =
            serde_json::json!({"ring": ring, "shape": shape, "color": color, "width": width});
        arkts(token, "feedback", &payload.to_string());
    }
    fn haptic(
        &self,
        _: i64,
        pulse: lingxia_view_harmony::lingxia_view::interaction::view::HapticKind,
    ) {
        use lingxia_view_harmony::lingxia_view::interaction::view::HapticKind;
        let _ = crate::device::haptics(match pulse {
            HapticKind::Selection => crate::device::HapticKind::Selection,
            HapticKind::Short => crate::device::HapticKind::Short,
            HapticKind::Long => crate::device::HapticKind::Long,
        });
    }
    fn focus_gained(&self, token: i64) {
        arkts(token, "focusGained", "");
    }
    fn top_layer(&self, token: i64, modal: bool) {
        arkts(token, "topLayer", if modal { "true" } else { "false" });
    }
    fn video_fullscreen(&self, token: i64, on: bool) {
        arkts(token, "videoFullscreen", if on { "true" } else { "false" });
    }
    fn chrome_snapshot(&self, token: i64, generation: u64) {
        arkts(token, "chromeSnapshot", &generation.to_string());
    }
    fn video_orientation(
        &self,
        token: i64,
        orientation: Option<lingxia_view_harmony::lingxia_view::scene::video::Orientation>,
    ) {
        gpu_page::video_orientation(token, orientation.map(gpu_page::state::page_orientation));
    }
    fn console(&self, token: i64, level: log::Level, message: &str) {
        gpu_page::console(token, level, message);
    }
    fn copy(&self, text: &str, html: Option<&str>, done: Box<dyn FnOnce(bool) + Send>) {
        let id = ask(&COPY_WAITERS, done);
        let content = serde_json::json!({"text": text, "html": html.unwrap_or_default()});
        if !arkts_called(id as Token, "copy", &content.to_string()) {
            answer(&COPY_WAITERS, id, false);
        }
    }
    fn paste(&self, token: i64, done: Box<dyn FnOnce(Clipboard) + Send>) {
        let read = move |handed: Handed| {
            let Handed {
                offered,
                text,
                html,
                files,
                omitted,
            } = handed;
            copy_files(token, files, omitted, move |files, files_omitted| {
                let contents = Contents {
                    text,
                    html,
                    files,
                    files_omitted,
                };
                done(Clipboard::read(offered, contents));
            });
        };
        let id = ask(&CLIPBOARD_WAITERS, Box::new(read));
        if !arkts_called(id as Token, "readClipboard", "") {
            answer(&CLIPBOARD_WAITERS, id, Handed::default());
        }
    }
    fn text_menu(&self, token: i64, menu: &str) {
        arkts(token, "textMenu", menu);
    }
    fn cursor(&self, token: i64, cursor: &str) {
        arkts(token, "cursor", cursor);
    }
    fn selection_handles(&self, token: i64, handles: &str) {
        arkts(token, "selectionHandles", handles);
    }
    fn autofill_fields(&self, token: i64, fields: &str) {
        arkts(token, "autofill", fields);
    }
    fn autofill_ended(&self, token: i64) {
        arkts(token, "autofillEnded", "");
    }
    fn host_chrome(&self, token: i64, chrome: &HostChrome) {
        let argb = |[r, g, b, a]: [u8; 4]| u32::from_be_bytes([a, r, g, b]);
        let payload = serde_json::json!({
            "canvas": argb(chrome.canvas), "bar": argb(chrome.bar), "barLine": argb(chrome.bar_line),
            "content": argb(chrome.content), "contentMuted": argb(chrome.content_muted),
            "accent": argb(chrome.accent), "dark": chrome.dark,
        });
        arkts(token, "hostChrome", &payload.to_string());
    }
    fn sync_webviews(
        &self,
        token: i64,
        mounts: &[lingxia_view_harmony::lingxia_view::scene::webview::WebViewMount],
    ) {
        gpu_page::webviews::sync_webviews(
            token,
            mounts,
            deliver_harmony_webview,
            sync_harmony_webviews_ui,
        );
    }
    fn picture_webviews(&self, token: i64, web_ids: &[String], scale: f32) {
        let payload = serde_json::json!({ "ids": web_ids, "scale": scale });
        arkts(token, "pictureWebviews", &payload.to_string());
    }
    fn exit_webview_fullscreen(&self, token: i64, web_id: &str) {
        gpu_page::webviews::exit_webview_fullscreen(token, web_id);
    }
    fn command_webview(
        &self,
        token: i64,
        web_id: &str,
        command: lingxia_view_harmony::lingxia_view::WebViewCommand,
    ) {
        gpu_page::webviews::command_webview(
            token,
            web_id,
            command,
            deliver_harmony_webview,
            sync_harmony_webviews_ui,
        );
    }
    fn clear_webviews(&self, token: i64) {
        gpu_page::webviews::clear_webviews(token, Some(clear_harmony_webviews_ui));
    }
}

fn deliver_harmony_webview(
    token: Token,
    web_id: String,
    event: lingxia_view_harmony::lingxia_view::WebViewInbound,
) {
    lingxia_view_harmony::webview_event(token, web_id, event);
}

fn sync_harmony_webviews_ui(
    token: Token,
    mounts: &[lingxia_view_harmony::lingxia_view::scene::webview::WebViewMount],
) {
    let payload: Vec<serde_json::Value> = mounts
        .iter()
        .map(|m| {
            serde_json::json!({
                "webId": m.web_id,
                "webTag": gpu_page::webviews::child_webtag(token, &m.web_id).unwrap_or_default(),
                "bounds": m.bounds,
                "visibleBounds": m.visible_bounds,
                "radius": m.radius,
                "radii": m.radii,
                "clips": m.clips,
                "occluders": m.occluders,
                "degraded": m.degraded,
                "accessibilityHidden": m.accessibility_hidden,
                "handlesDrags": m.handles_drags,
                "dark": m.dark,
            })
        })
        .collect();
    let json = if payload.is_empty() {
        String::new()
    } else {
        serde_json::Value::Array(payload).to_string()
    };
    arkts(token, "webviews", &json);
}

fn clear_harmony_webviews_ui(token: Token) {
    arkts(token, "webviews", "");
}

type ScreenshotWaiters = std::sync::Mutex<HashMap<u64, Box<dyn FnOnce(Option<String>) + Send>>>;
static SCREENSHOT_WAITERS: std::sync::LazyLock<ScreenshotWaiters> =
    std::sync::LazyLock::new(Default::default);
static NEXT_REQUEST_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// What ArkTS found on the clipboard; its files are open while the waiter runs.
#[derive(Default)]
struct Handed {
    offered: bool,
    text: String,
    html: String,
    files: Vec<GpuPageFile>,
    omitted: bool,
}

/// Who waits for `GpuPages` to answer request `id`.
type Waiters<T> = std::sync::LazyLock<std::sync::Mutex<HashMap<u64, Box<dyn FnOnce(T) + Send>>>>;
static CLIPBOARD_WAITERS: Waiters<Handed> = Waiters::new(Default::default);
static COPY_WAITERS: Waiters<bool> = Waiters::new(Default::default);

fn ask<T>(waiters: &Waiters<T>, done: Box<dyn FnOnce(T) + Send>) -> u64 {
    let id = NEXT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut waiters = waiters.lock().unwrap_or_else(|p| p.into_inner());
    waiters.insert(id, done);
    id
}

fn answer<T>(waiters: &Waiters<T>, id: u64, with: T) {
    let waiter = waiters
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&id);
    if let Some(waiter) = waiter {
        waiter(with);
    }
}

/// A pasted or dropped file ArkTS holds open; it closes `fd` when the call returns.
#[napi(object)]
pub struct GpuPageFile {
    pub fd: i32,
    pub name: String,
    pub mime: String,
}

/// Copies `files` into the page's app off the main thread; `done` hears the frame contract's
/// `HostFile`s, and whether any was left out, `omitted` telling of those before.
fn copy_files(
    token: Token,
    files: Vec<GpuPageFile>,
    omitted: bool,
    done: impl FnOnce(Vec<serde_json::Value>, bool) + Send + 'static,
) {
    use std::os::fd::BorrowedFd;
    let held: Vec<_> = files
        .into_iter()
        .map(|file| {
            // SAFETY: ArkTS keeps the descriptor open for the length of this call.
            let open = (file.fd >= 0)
                .then(|| unsafe { BorrowedFd::borrow_raw(file.fd) }.try_clone_to_owned());
            (open.and_then(|fd| fd.ok()).map(std::fs::File::from), file)
        })
        .collect();
    if held.is_empty() {
        return done(Vec::new(), omitted);
    }
    std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
        let all = held.len();
        let copies: Vec<serde_json::Value> = held
            .into_iter()
            .filter_map(|(open, file)| {
                let copy = open.ok_or("VIEW_INPUT: file not open".to_owned());
                copy.and_then(|open| {
                    let source = lxapp::GpuFileSource::Open(&open);
                    gpu_page::import_file(token, source, &file.name, &file.mime)
                })
                .and_then(|json| serde_json::from_str(&json).map_err(|error| error.to_string()))
                .inspect_err(|error| log::warn!(target: "lingxia_view", "file not copied: {error}"))
                .ok()
            })
            .collect();
        let omitted = omitted || copies.len() < all;
        done(copies, omitted);
    }));
}

struct HarmonyPage {
    token: Token,
    port: lingxia_view_harmony::lingxia_view::session::host::LogicPort,
    stale: lingxia_view_harmony::lingxia_view::session::host::StaleMark,
}

impl NativePage for HarmonyPage {
    fn connect(
        &self,
        generation: GpuViewGeneration,
    ) -> std::result::Result<(), lingxia_error::Error> {
        on_page(self.token, move |page| {
            page.with_host(|host| host.connect(ConnectionTicket::new(generation.get())));
        });
        Ok(())
    }
    fn deliver(
        &self,
        generation: GpuViewGeneration,
        message: lxapp::GpuViewMessage,
    ) -> std::result::Result<(), lingxia_error::Error> {
        self.port.deliver(
            ConnectionTicket::new(generation.get()),
            gpu_page::state::message_to_view(message),
        );
        Ok(())
    }
    fn write_state(
        &self,
        generation: GpuViewGeneration,
        write: lxapp::GpuStateWrite,
    ) -> std::result::Result<(), lingxia_error::Error> {
        self.port.write_state(
            ConnectionTicket::new(generation.get()),
            gpu_page::state::to_view(write),
        );
        Ok(())
    }
    fn request_leave(
        &self,
        generation: GpuViewGeneration,
        reason: &str,
    ) -> std::result::Result<(), lingxia_error::Error> {
        let reason = reason.to_owned();
        on_page(self.token, move |page| {
            page.with_host(|host| {
                host.request_leave(ConnectionTicket::new(generation.get()), reason)
            });
        });
        Ok(())
    }
    fn update_environment(
        &self,
        update: &serde_json::Value,
    ) -> std::result::Result<(), lingxia_error::Error> {
        let update = update.to_string();
        on_page(self.token, move |page| {
            if let Some(Err(error)) = page.with_host(|host| host.update_environment(&update)) {
                log::warn!("GPU environment update rejected: {error}");
            }
        });
        Ok(())
    }
    fn reload(&self, source: &str) -> std::result::Result<(), lingxia_error::Error> {
        self.stale.set();
        let source = source.to_owned();
        on_page(self.token, move |page| {
            page.with_host(|host| host.load(source));
        });
        Ok(())
    }
    #[cfg(feature = "devtool")]
    fn swap_module(&self, source: &str) -> std::result::Result<(), lingxia_error::Error> {
        let source = source.to_owned();
        on_page(self.token, move |page| {
            page.with_host(|host| host.swap_module(source));
        });
        Ok(())
    }
    fn park(&self) -> std::result::Result<(), lingxia_error::Error> {
        self.stale.set();
        on_page(self.token, |page| {
            page.with_host(|host| host.park());
        });
        Ok(())
    }
    fn page_left(&self) -> std::result::Result<(), lingxia_error::Error> {
        on_page(self.token, |page| {
            page.with_host(|host| host.page_left());
        });
        Ok(())
    }
    fn retain_surface(&self, retained: bool) -> std::result::Result<(), lingxia_error::Error> {
        arkts(
            self.token,
            "retainSurface",
            if retained { "true" } else { "false" },
        );
        if retained {
            on_page(self.token, |page| page.trim_surface());
        }
        Ok(())
    }
    fn automation(&self, request: serde_json::Value, reply: AutomationReply) {
        let token = self.token;
        lingxia_view_harmony::post_main(Box::new(move || {
            // The snapshot composites ArkWeb as the screen shows it: one that has not drawn yet
            // fails the capture, which the automation side retries.
            if request["op"] == "screenshot"
                && let Some(Some(Err(error))) = with_page(token, |page| {
                    page.with_host(|host| host.web_capture_ready(request["allowNotReady"] == true))
                })
            {
                reply(Err(error));
                return;
            }
            let has_webviews = request["op"] == "screenshot"
                && gpu_page::webviews::has_webviews(token)
                && with_page(token, |_| ()).is_some();
            if has_webviews {
                let req_id = NEXT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let reply_cell = Arc::new(std::sync::Mutex::new(Some(reply)));
                let fallback_reply = Arc::clone(&reply_cell);
                SCREENSHOT_WAITERS
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(
                        req_id,
                        Box::new(move |png_b64| {
                            if let Some(png_b64) = png_b64 {
                                if let Some(r) =
                                    reply_cell.lock().unwrap_or_else(|p| p.into_inner()).take()
                                {
                                    r(Ok(serde_json::json!({ "png": png_b64 })));
                                }
                                return;
                            }
                            lingxia_view_harmony::post_main(Box::new(move || {
                                let Some(r) = fallback_reply
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .take()
                                else {
                                    return;
                                };
                                r(capture_gpu_only_png(token));
                            }));
                        }),
                    );
                arkts(token, "screenshot", &req_id.to_string());
                return;
            }
            let answer = with_page(token, |page| {
                if request["op"] != "screenshot" {
                    return page
                        .with_host(|host| host.automation_request(&request))
                        .unwrap_or_else(|| Err("page is not active".into()));
                }
                capture_page_png(page)
            });
            reply(answer.unwrap_or_else(|| Err("page is not active".into())));
        }));
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

struct Factory;

impl NativeFactory for Factory {
    fn create(
        &self,
        token: Token,
        page: &PageInstance,
        request: Creation,
    ) -> std::result::Result<(), lingxia_error::Error> {
        let describe = serde_json::json!({
            "appId": page.appid(), "path": page.path(), "webTag": page.webtag().to_string(),
            "pageInstanceId": page.instance_id_string(),
        })
        .to_string();
        lingxia_view_harmony::post_main(Box::new(move || {
            // ArkTS must know the token before the host's first events, sent during creation;
            // it builds the page's ContentSlot, then mounts it with `gpuPageMount`.
            arkts(token, "create", &describe);
            let created = Page::new(token, Arc::new(Bridge), &request.worker, request.logic)
                .and_then(|page| {
                    let (port, stale) = page
                        .with_host(|host| {
                            host.load(request.source);
                            (host.logic_port(), host.stale_mark())
                        })
                        .ok_or_else(|| "GPU page has no host".to_string())?;
                    PAGES.with(|pages| pages.borrow_mut().insert(token, page));
                    Ok(Arc::new(HarmonyPage { token, port, stale }) as Arc<dyn NativePage>)
                });
            if created.is_err() {
                arkts(token, "dispose", "");
            }
            gpu_page::created(token, created);
        }));
        Ok(())
    }

    fn dispose(&self, token: Token) {
        lingxia_view_harmony::post_main(Box::new(move || {
            let page = PAGES.with(|pages| pages.borrow_mut().remove(&token));
            drop(page);
            arkts(token, "dispose", "");
        }));
    }
}

/// The live GPU page token of `page`, or 0: the container hosts a `GpuPage` for it.
pub(super) fn token_of(page: &PageInstance) -> i64 {
    gpu_page::native_view(page)
        .and_then(|native| {
            native
                .as_any()
                .downcast_ref::<HarmonyPage>()
                .map(|p| p.token)
        })
        .unwrap_or(0)
}

/// Mount the page's XComponent node into the ArkTS `NodeContent` its `GpuPage` built.
#[napi]
pub fn gpu_page_mount(env: Env, token: i64, content: Unknown<'_>) -> bool {
    // Overlay tokens are negative and live outside the lxapp registry.
    if token > 0 && !gpu_page::can_mount(token) {
        return false;
    }
    with_page(token, |page| {
        // SAFETY: NAPI calls arrive on the main thread with their live env and value.
        unsafe { page.mount(env.raw(), content.raw()) }
            .inspect_err(|error| log::warn!(target: "lingxia_view", "GPU page {token}: {error}"))
            .is_ok()
    })
    .unwrap_or(false)
}

/// The page's surroundings after layout or a change: the same facts as Android's
/// `GpuPlatform.environment` JSON (`width`/`height` are the surface's, in device pixels),
/// plus the page's top-left on screen.
#[napi]
pub fn gpu_page_measured(token: i64, facts: String, origin_x: f64, origin_y: f64) {
    let Ok(facts) = serde_json::from_str::<serde_json::Value>(&facts) else {
        return log::warn!(target: "lingxia_view", "GPU page {token}: malformed facts");
    };
    let number = |key: &str| facts[key].as_f64().unwrap_or(0.0) as f32;
    let edges = |key: &str| {
        let mut edges = [0.0; 4];
        for (edge, value) in edges
            .iter_mut()
            .zip(facts[key].as_array().into_iter().flatten())
        {
            *edge = value.as_f64().unwrap_or(0.0) as f32;
        }
        edges
    };
    let facts = DeviceFacts {
        width: facts["width"].as_u64().unwrap_or(0) as u32,
        height: facts["height"].as_u64().unwrap_or(0) as u32,
        scale: number("scale"),
        os: "harmony".into(),
        dark: facts["dark"].as_bool().unwrap_or(false),
        system_insets: edges("system_insets"),
        chrome_insets: edges("chrome_insets"),
        keyboard: number("keyboard"),
        locale: facts["locale"].as_str().unwrap_or_default().to_owned(),
        fine_pointer: facts["fine_pointer"].as_bool().unwrap_or(false),
        animation_scale: facts["animation_scale"].as_f64().map_or(1.0, |v| v as f32),
        reduce_motion: facts["reduce_motion"].as_bool().unwrap_or(false),
        high_contrast: facts["high_contrast"].as_bool().unwrap_or(false),
        text_scale: facts["text_scale"].as_array().map(|rows| {
            rows.iter()
                .filter_map(|row| Some([row[0].as_f64()? as f32, row[1].as_f64()? as f32]))
                .collect()
        }),
        hour_cycle: facts["hour_cycle"].as_str().map(str::to_owned),
        // i18n.Calendar counts 1 = Sunday.
        first_weekday: facts["first_weekday"]
            .as_u64()
            .and_then(DeviceFacts::weekday_from_sunday_first),
        time_zone: facts["time_zone"].as_str().map(str::to_owned),
        hinge: facts.get("hinge").filter(|h| !h.is_null()).cloned(),
        // Bar and optional bar-local selection rect in device pixels.
        tab_bar: facts["tab_bar"].as_array().and_then(|shape| {
            let n = |i: usize| shape.get(i)?.as_f64().map(|v| v as f32);
            Some(lingxia_view_harmony::lingxia_view::platform::ChromeShape {
                rect: [n(0)?, n(1)?, n(2)?, n(3)?],
                radius: n(4)?,
                lens: match (n(5), n(6), n(7), n(8)) {
                    (Some(x), Some(y), Some(w), Some(h)) => Some([x, y, w, h]),
                    _ => None,
                },
                solid: facts["tab_bar_solid"].as_bool().unwrap_or(false),
            })
        }),
    };
    lxapp::set_system_high_contrast(facts.high_contrast);
    with_page(token, |page| {
        page.measured(facts, [origin_x as f32, origin_y as f32]);
    });
}

/// A host bar's premultiplied RGBA8 rows (top row first) to draw under the open top layer at
/// `x, y, w, h` in surface pixels; `edge` 0 top, 1 bottom. Returns the generation a presented
/// frame reports once it shows the bar, or 0 when the rows do not match the size.
#[napi]
#[allow(clippy::too_many_arguments)]
pub fn gpu_page_chrome_snapshot(
    token: i64,
    edge: i32,
    rows: ArrayBuffer,
    width: u32,
    height: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> i64 {
    if rows.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return 0;
    }
    let edge = if edge == 0 {
        lingxia_view_harmony::lingxia_view::ChromeEdge::Top
    } else {
        lingxia_view_harmony::lingxia_view::ChromeEdge::Bottom
    };
    let rgba = rows.to_vec();
    let rect = [x as f32, y as f32, w as f32, h as f32];
    with_page(token, |page| {
        page.with_host(|host| host.set_chrome_snapshot(edge, rgba, width, height, rect))
    })
    .flatten()
    .map_or(0, |generation| {
        i64::try_from(generation).unwrap_or(i64::MAX)
    })
}

/// A PNG of the page's `<webview>` `web_id`, asked for by `pictureWebviews`.
#[napi]
pub fn gpu_page_web_view_picture(token: i64, web_id: String, png: ArrayBuffer) {
    let png = png.to_vec();
    let _ = with_page(token, move |page| {
        page.with_host(|host| host.webview_picture(web_id, png))
    });
}

/// The bars show again before the top layer closed: the page drops their snapshots.
#[napi]
pub fn gpu_page_decline_chrome_snapshot(token: i64) {
    with_page(token, |page| {
        page.with_host(|host| host.decline_chrome_snapshot())
    });
}

#[napi]
pub fn gpu_page_set_visible(token: i64, visible: bool) {
    with_page(token, |page| {
        page.with_host(|host| host.set_visible(visible))
    });
}

#[napi]
pub fn gpu_page_window_visible(token: i64, visible: bool) {
    with_page(token, |page| {
        page.with_host(|host| host.window_visible(visible))
    });
}

/// The wall clock was set or the time zone changed: every page reading the time hears it.
#[napi]
pub fn gpu_pages_time_changed() {
    PAGES.with(|pages| {
        for page in pages.borrow().values() {
            page.with_host(|host| host.time_changed());
        }
    });
}

/// A sheet drag took the touches: GPU pages end theirs as cancels.
#[napi]
pub fn gpu_pages_cancel_touches() {
    lingxia_view_harmony::cancel_touches();
}

#[napi]
pub fn gpu_page_window_focus(token: i64, focused: bool) {
    with_page(token, |page| {
        page.with_host(|host| {
            if !focused {
                host.adapter().keyboard_lost(host);
            }
        })
    });
}

/// The answer to a `focusGained` event whose focus a key moved.
#[napi]
pub fn gpu_page_focus_by_key(token: i64) {
    lingxia_view_harmony::focus_by_key(token);
}

/// The browser that covered the pages closed.
#[napi]
pub fn gpu_pages_return_focus() {
    lingxia_view_harmony::return_focus();
}

/// The container holds a picture over the page; an `uncover` event says when to drop it.
#[napi]
pub fn gpu_page_cover(token: i64) {
    with_page(token, |page| page.cover());
}

/// The page's newest frame: width and height (u32 little-endian), then straight RGBA rows.
#[napi]
pub fn gpu_page_frame(token: i64) -> Option<Uint8Array> {
    let (width, height, pixels) = lingxia_view_harmony::frame(token)?;
    let mut out = Vec::with_capacity(8 + pixels.len());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&pixels);
    Some(Uint8Array::new(out))
}

#[napi]
pub fn gpu_page_reveal(token: i64, surface_holds_frame: bool) {
    with_page(token, |page| {
        page.with_host(|host| host.reveal(surface_holds_frame))
    });
}

/// The container's push or pop slide of this page begins.
#[napi]
pub fn gpu_page_transition_start(token: i64, pop: bool) {
    with_page(token, |page| {
        page.with_host(|host| host.transition(TransitionEvent::Start { pop }))
    });
}

/// A rendered frame of the slide with how far it has moved, in any unit.
#[napi]
pub fn gpu_page_transition_frame(token: i64, at: f64) {
    with_page(token, |page| {
        page.with_host(|host| host.transition(TransitionEvent::Frame { at: at as f32 }))
    });
}

#[napi]
pub fn gpu_page_transition_end(token: i64) {
    with_page(token, |page| {
        page.with_host(|host| host.transition(TransitionEvent::End))
    });
}

/// The recovery panel's button: the action the last failure offered.
#[napi]
pub fn gpu_page_retry(token: i64) {
    with_page(token, |page| page.with_host(|host| host.retry()));
}

/// The recovery panel's Back; false when the page could not leave.
#[napi]
pub fn gpu_page_back(token: i64) -> bool {
    gpu_page::go_back(token)
}

/// The localized phrases GPU page accessibility speaks, from ArkTS resources: a JSON object
/// by phrase name.
#[napi]
pub fn gpu_page_accessibility_strings(phrases: String) {
    lingxia_view_harmony::set_accessibility_strings(&phrases);
}

/// A drag ArkWeb yielded at its page's edge (`phase` 0 down, 1 move, 2 up, 3 cancel), vp.
#[napi]
pub fn gpu_page_web_handoff(token: i64, phase: i32, x: f64, y: f64, vx: f64, vy: f64) {
    lingxia_view_harmony::web_handoff(
        token,
        phase.clamp(0, 3) as u8,
        [x as f32, y as f32],
        [vx as f32, vy as f32],
    );
}

/// Back: true when the page closed its own top layer.
#[napi]
pub fn gpu_page_close_request(token: i64) -> bool {
    with_page(token, |page| page.with_host(|host| host.close_request()))
        .flatten()
        .unwrap_or(false)
}

/// Pull to refresh asks whether the page scrolls at a virtual-pixel point.
#[napi]
pub fn gpu_page_can_scroll_vertically(token: i64, x: f64, y: f64, direction: i32) -> bool {
    with_page(token, |page| {
        page.with_host(|host| host.can_scroll_vertically_at([x as f32, y as f32], direction))
    })
    .flatten()
    .unwrap_or(false)
}

/// Edge back asks whether a rightward drag from a screen point (device pixels) scrolls the page.
#[napi]
pub fn gpu_page_scrolls_right_at(token: i64, screen_x: f64, screen_y: f64) -> bool {
    with_page(token, |page| {
        page.scrolls_right_at([screen_x as f32, screen_y as f32])
    })
    .unwrap_or(false)
}

/// Edge back from the screen's very edge asks only whether a pinch or a pen beside other contacts
/// is under way.
#[napi]
pub fn gpu_page_holds_touches(token: i64) -> bool {
    with_page(token, |page| page.holds_touches()).unwrap_or(false)
}

/// The text menu's actions, in `GpuTextMenu.ACTIONS` order.
#[napi]
pub fn gpu_page_text_menu_action(token: i64, action: i32) -> bool {
    use lingxia_view_harmony::lingxia_view::session::host::MenuAction;
    let action = match action {
        0 => MenuAction::Cut,
        1 => MenuAction::Copy,
        2 => MenuAction::Paste,
        3 => MenuAction::SelectAll,
        4 => MenuAction::Undo,
        5 => MenuAction::Redo,
        _ => return false,
    };
    with_page(token, |page| page.text_menu_action(action)).unwrap_or(false)
}

/// The clipboard after a `readClipboard` event: whether it says it holds something to paste, and
/// what it handed over; `omitted` when a file of it could not be opened.
#[napi]
pub fn gpu_page_clipboard_read(
    request_id: String,
    offered: bool,
    text: String,
    html: String,
    files: Vec<GpuPageFile>,
    omitted: bool,
) {
    if let Ok(id) = request_id.parse::<u64>() {
        let handed = Handed {
            offered,
            text,
            html,
            files,
            omitted,
        };
        answer(&CLIPBOARD_WAITERS, id, handed);
    }
}

/// Whether the clipboard took what a `copy` event brought.
#[napi]
pub fn gpu_page_copied(request_id: String, written: bool) {
    if let Ok(id) = request_id.parse::<u64>() {
        answer(&COPY_WAITERS, id, written);
    }
}

/// A file drag from another app is over a virtual-pixel point of the page, or `inside` no more.
/// True when an `onDrop` element there takes a drop.
#[napi]
pub fn gpu_page_file_drag(token: i64, inside: bool, x: f64, y: f64) -> bool {
    with_page(token, |page| {
        page.file_drag(inside.then_some([x as f32, y as f32]))
    })
    .unwrap_or(false)
}

/// Files dropped at a virtual-pixel point; the element under it hears them once they are copied.
#[napi]
pub fn gpu_page_file_drop(token: i64, x: f64, y: f64, files: Vec<GpuPageFile>, omitted: bool) {
    copy_files(token, files, omitted, move |files, omitted| {
        let omitted = if omitted { vec!["files"] } else { Vec::new() };
        let drop = serde_json::json!({"files": files, "omitted": omitted}).to_string();
        on_page(token, move |page| {
            page.file_drop([x as f32, y as f32], &drop)
        });
    });
}

/// A credential field's autofill proxy holds `text`: typed, or filled by Password Vault.
#[napi]
pub fn gpu_page_autofill_text(token: i64, identity: String, text: String) {
    with_page(token, |page| page.autofill_text(&identity, &text));
}

/// The return key in a credential field's autofill proxy.
#[napi]
pub fn gpu_page_autofill_submit(token: i64, identity: String) {
    with_page(token, |page| page.autofill_submit(&identity));
}

/// Whether a keyboard that hides now comes back at once for another editor of the page.
#[napi]
pub fn gpu_page_keyboard_returns(token: i64) -> bool {
    with_page(token, |page| page.keyboard_returns()).unwrap_or(false)
}

/// A credential field's autofill proxy lost the keyboard.
#[napi]
pub fn gpu_page_autofill_blurred(token: i64, identity: String) {
    with_page(token, |page| page.autofill_blurred(&identity));
}

#[napi]
pub fn gpu_page_text_menu_dismissed(token: i64) {
    with_page(token, |page| page.text_menu_dismissed());
}

#[napi]
pub fn gpu_page_text_handle_drag(token: i64, active: bool) {
    with_page(token, |page| page.text_handle_drag(active));
}

#[napi]
pub fn gpu_page_move_text_selection(token: i64, which: i32, x: f64, y: f64) {
    with_page(token, |page| {
        page.move_text_selection(which.clamp(0, 1) as u8, [x as f32, y as f32])
    });
}

#[napi]
pub fn gpu_page_input_blocked(token: i64) -> bool {
    with_page(token, |page| page.with_host(|host| host.input_blocked()))
        .flatten()
        .unwrap_or(false)
}

fn capture_gpu_only_png(token: Token) -> std::result::Result<serde_json::Value, String> {
    with_page(token, capture_page_png).unwrap_or_else(|| Err("page is not active".into()))
}

fn capture_page_png(page: &Page) -> std::result::Result<serde_json::Value, String> {
    use base64::Engine;
    match page.screenshot_png() {
        Ok(Some(png)) => Ok(serde_json::json!({
            "png": base64::engine::general_purpose::STANDARD.encode(png)
        })),
        Ok(None) => Err(page
            .with_host(|host| host.first_frame_failure())
            .flatten()
            .unwrap_or_else(|| "E_PAGE_NOT_READY: no presented frame".into())),
        Err(error) => Err(error),
    }
}

/// Completes a composited GPU page screenshot (`GpuPages` `screenshot` event).
#[napi]
pub fn gpu_page_screenshot_reply(request_id: String, png_base64: String) {
    let Ok(id) = request_id.parse::<u64>() else {
        return;
    };
    let waiter = SCREENSHOT_WAITERS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&id);
    if let Some(waiter) = waiter {
        waiter((!png_base64.is_empty()).then_some(png_base64));
    }
}

/// The GPU token of a page instance, or 0 for a WebView page.
#[napi]
pub fn gpu_page_token(page_instance_id: String) -> i64 {
    lxapp::find_page_by_instance_id(&page_instance_id).map_or(0, |page| token_of(&page))
}
