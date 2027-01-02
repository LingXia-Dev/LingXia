//! The HarmonyOS adapter for the GPU View host: one [`Page`] per native XComponent
//! node, mounted in an ArkTS `ContentSlot`. Rust owns the page's `ViewHost`; ArkTS
//! owns the slot and the chrome around it. Every [`Page`] method runs on the main thread.
#![cfg(target_env = "ohos")]
use lingxia_view::platform::{DeviceFacts, HostChrome};
use lingxia_view::session::host::{Failure, ViewHost, ViewWorker};
use std::sync::Arc;

mod accessibility;
mod adapter;
mod audio;
mod autofill;
#[cfg(feature = "gpu")]
mod blit;
mod dispatch;
mod fonts;
mod ime;
#[cfg(feature = "gpu")]
pub mod imported;
mod mouse;
#[cfg(feature = "gpu")]
use lingxia_view::renderer::render_thread as render;
mod surface;
mod sys;
mod typing;
#[cfg(feature = "gpu")]
mod video;
mod xcomponent;

pub use adapter::HarmonyAdapter;
pub use dispatch::{install as install_main_thread, post_after, post_main};
pub use lingxia_view;
pub use napi_sys_ohos;
pub use typing::{Clipboard, Contents};

/// The embedding host's half: ArkTS chrome around the page and the lxapp page binding.
/// Calls arrive on the main thread unless a method says otherwise.
pub trait Shell: Send + Sync + 'static {
    fn loaded(&self, token: i64);
    /// A frame for `connection` reached the screen; 0 is a standalone page.
    fn presented(&self, token: i64, connection: u64);
    /// The View worker thread: what the View sends Logic for `connection`, in order.
    fn logic(
        &self,
        token: i64,
        connection: u64,
        messages: Vec<lingxia_view::session::logic::ToLogic>,
    );
    /// What became of Logic's typed state writes for `connection`.
    fn state(&self, token: i64, connection: u64, signal: lingxia_view::session::state::StateSignal);
    /// Restart the Logic connection after a session failure; false when it cannot.
    fn restart(&self, token: i64, connection: u64) -> bool;
    fn recovery(&self, token: i64, failure: Option<&Failure>);
    /// A shown page owed a frame this long; see `HostEvents::frame_gap`.
    fn frame_gap(&self, token: i64, owed_ms: u64) {
        let _ = (token, owed_ms);
    }
    /// A page was shown blank this long; see `HostEvents::blank_shown`.
    fn blank_shown(&self, token: i64, blank_ms: u64) {
        let _ = (token, blank_ms);
    }
    /// Show the page in place of the outgoing one; see `HostEvents::revealed`.
    fn revealed(&self, token: i64, hold_surface: bool);
    /// After [`Page::cover`], a frame in the current size and appearance is on screen.
    fn uncover(&self, token: i64);
    /// Load authorized image bytes; `done` runs once unless the handle is dropped first.
    fn load_image(
        &self,
        token: i64,
        source: String,
        done: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>,
    ) -> Box<dyn Send>;
    /// The URL the platform player opens for a page's `<video src>`; called on the View worker.
    fn video_url(&self, token: i64, source: &str) -> Result<String, String> {
        let _ = token;
        Ok(source.to_owned())
    }
    /// Writes `canvas.toImage`'s bytes as a temporary file of the page's app; answers its path.
    fn write_picture(&self, token: i64, bytes: &[u8], extension: &str) -> Result<String, String> {
        let _ = (token, bytes, extension);
        Err("VIEW_CANVAS: this host keeps no pictures".into())
    }
    /// The page's credential fields for the SDK's autofill proxies, a JSON array; see `autofill`.
    fn autofill_fields(&self, token: i64, fields: &str) {
        let _ = (token, fields);
    }
    /// The page's last autofillable field left: offer to save, then drop the proxies.
    fn autofill_ended(&self, token: i64) {
        let _ = token;
    }
    /// Draw press (`ring` false) or focus-ring feedback, or clear it when `shape` is empty:
    /// the node's rounded rect then its clip masks, virtual pixels; `color` is ARGB.
    fn feedback(&self, token: i64, ring: bool, shape: &[f32], color: u32, width: f32);
    /// A haptic pulse: the selection tick, or a short or long vibration.
    fn haptic(&self, token: i64, pulse: lingxia_view::interaction::view::HapticKind);
    /// The page's node took ArkUI focus. Call [`focus_by_key`] back when the focus system is in
    /// its keyboard state; a touch or a page switch focuses the node too and must show no ring.
    fn focus_gained(&self, token: i64);
    /// A top-layer dialog opened or closed; while open the page covers the host's bars.
    fn top_layer(&self, token: i64, modal: bool);
    /// A player is shown full screen, or no longer is: the host hides its bars meanwhile.
    fn video_fullscreen(&self, token: i64, on: bool);
    /// The presented frame draws the host's bar snapshots up to `generation`; 0 when none.
    fn chrome_snapshot(&self, token: i64, generation: u64) {
        let _ = (token, generation);
    }
    /// A full-screen video asks the window for its orientation, or gives it back (`None`).
    fn video_orientation(
        &self,
        token: i64,
        orientation: Option<lingxia_view::scene::video::Orientation>,
    );
    /// The View worker thread: a line page `token`'s `console` wrote.
    fn console(&self, token: i64, level: log::Level, message: &str) {
        let _ = token;
        log::log!(target: "lingxia_view::console", level, "{message}");
    }
    /// Put `text`, with `html` for apps that take formatting, on the clipboard; `done` hears whether
    /// it is there. Once, on any thread.
    fn copy(&self, text: &str, html: Option<&str>, done: Box<dyn FnOnce(bool) + Send>);
    /// Read the clipboard, its files copied into page `token`'s app; `done` runs once, on any thread.
    fn paste(&self, token: i64, done: Box<dyn FnOnce(Clipboard) + Send>);
    /// Show or move the text menu (frame-contract `TextMenu` JSON), or close it (empty).
    fn text_menu(&self, token: i64, menu: &str);
    /// The mouse or pen cursor over the page (a `cursor` wire name), or empty to leave it.
    fn cursor(&self, token: i64, cursor: &str) {
        let _ = (token, cursor);
    }
    /// Place the handles of a static-text selection (`{identity, color, ends}`), or remove
    /// them (empty).
    fn selection_handles(&self, token: i64, handles: &str);
    fn host_chrome(&self, token: i64, chrome: &HostChrome);
    /// Reconcile embedded `<webview>` mounts on the main thread.
    fn sync_webviews(&self, token: i64, mounts: &[lingxia_view::scene::webview::WebViewMount]) {
        let _ = (token, mounts);
    }
    /// Picture each of `web_ids` for the page to draw while they cannot show live; the PNGs
    /// come back through [`lingxia_view::session::host::ViewHost::webview_picture`].
    fn picture_webviews(&self, token: i64, web_ids: &[String], scale: f32) {
        let _ = (token, web_ids, scale);
    }
    /// Exit web-initiated fullscreen on `web_id`.
    fn exit_webview_fullscreen(&self, token: i64, web_id: &str) {
        let _ = (token, web_id);
    }
    /// What the page asks of the document in `web_id`.
    fn command_webview(&self, token: i64, web_id: &str, command: lingxia_view::WebViewCommand) {
        let _ = (token, web_id, command);
    }
    /// Tear down all embedded `<webview>` mounts for `token`.
    fn clear_webviews(&self, token: i64) {
        let _ = token;
    }
}

/// Live pages and their nodes; main thread only, as are all ArkUI callbacks.
mod pages {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    pub(crate) type Host = ViewHost<HarmonyAdapter>;

    #[derive(Default)]
    struct Registry {
        hosts: HashMap<i64, Host>,
        nodes: HashMap<i64, xcomponent::Node>,
    }

    thread_local! {
        static PAGES: RefCell<Registry> = RefCell::new(Registry::default());
    }

    /// Runs `work` on page `token`'s host, never while the registry is borrowed.
    pub(crate) fn with<T>(token: i64, work: impl FnOnce(&Host) -> T) -> Option<T> {
        let host = PAGES.with(|pages| pages.borrow().hosts.get(&token).cloned())?;
        Some(work(&host))
    }

    pub(crate) fn all() -> Vec<Host> {
        PAGES.with(|pages| pages.borrow().hosts.values().cloned().collect())
    }

    pub(crate) fn node(token: i64) -> Option<sys::ArkUI_NodeHandle> {
        PAGES.with(|pages| Some(pages.borrow().nodes.get(&token)?.handle))
    }

    pub(crate) fn provider(token: i64) -> Option<*mut sys::ArkUI_AccessibilityProvider> {
        PAGES.with(|pages| {
            let provider = pages.borrow().nodes.get(&token)?.provider;
            (!provider.is_null()).then_some(provider)
        })
    }

    pub(crate) fn insert(token: i64, host: Host) {
        PAGES.with(|pages| pages.borrow_mut().hosts.insert(token, host));
    }

    pub(crate) fn mounted(token: i64, node: xcomponent::Node) {
        PAGES.with(|pages| pages.borrow_mut().nodes.insert(token, node));
    }

    /// Takes the page's host and its node; the node owns the ArkUI surface.
    pub(crate) fn remove(token: i64) -> (Option<Host>, Option<xcomponent::Node>) {
        PAGES.with(|pages| {
            let mut pages = pages.borrow_mut();
            (pages.hosts.remove(&token), pages.nodes.remove(&token))
        })
    }

    /// Swaps a mounted page's XComponent between `SURFACE` and `TEXTURE` when `<webview>` mounts
    /// enter or leave the scene; a no-op before `mount` or when the node already matches.
    pub(crate) fn rebind_node(token: i64) {
        let Some((host, old_node)) = PAGES.with(|pages| {
            let mut pages = pages.borrow_mut();
            let host = pages.hosts.get(&token)?.clone();
            let want_texture = host.adapter().wants_texture();
            if pages.nodes.get(&token)?.texture == want_texture {
                return None;
            }
            Some((host, pages.nodes.remove(&token)?))
        }) else {
            return;
        };
        let content = old_node.content;
        let want_texture = host.adapter().wants_texture();
        host.adapter().node_replaced(&host);
        drop(old_node);
        match xcomponent::Node::mount(token, content, want_texture) {
            Ok(node) => mounted(token, node),
            Err(error) => {
                log::warn!(target: "lingxia_view", "VIEW_SURFACE: rebind failed: {error}")
            }
        }
    }

    /// An accessibility Paste: the clipboard arrives later, so the action reports success now.
    pub(crate) fn paste(token: i64, id: u32) -> i32 {
        let Some(shell) = with(token, |host| host.adapter().shell.clone()) else {
            return sys::RESULT_FAILED;
        };
        let read = Box::new(move |clipboard: Clipboard| {
            let Clipboard::Holds(Contents { text, .. }) = clipboard else {
                return;
            };
            dispatch::post_main(Box::new(move || {
                with(token, |host| {
                    host.accessibility(
                        id,
                        lingxia_view::interaction::view::AccessibilityAction::Paste(text),
                    )
                });
            }));
        });
        shell.paste(token, read);
        sys::RESULT_SUCCESSFUL
    }
}

/// How an injected touch sequence ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchEnd {
    Up,
    Cancel,
    /// The finger stays down; a later sequence continues it.
    Hold,
}

/// Touch slop and the slowest fling of injected touches, as for real ones.
const INJECTED_SLOP_VP: f32 = 8.0;
const INJECTED_MIN_FLING_VP: f32 = 50.0;

/// One finger of an injected touch: the pointer id the page's pointer comes from, its timed
/// `[x, y, at_ms]` in logical pixels, and whether an earlier injection left it down.
pub struct InjectedFinger<'a> {
    pub id: u64,
    pub points: &'a [[f64; 3]],
    pub continued: bool,
}

/// Runs timed touches on page `token` as its node would take them, every finger together in
/// time order: a down first unless continued, then moves, then `end`. Blocking; never on the
/// main thread. Returns the events delivered.
pub fn inject(token: i64, fingers: &[InjectedFinger], end: TouchEnd) -> Result<u32, String> {
    use lingxia_view::interaction::view::{Pointer, PointerPhase};
    let scale =
        dispatch::run_on_main(move || pages::with(token, |host| host.adapter().placement().0))
            .flatten()
            .ok_or("page is not active")?;
    // Every sample by its time; fingers due together keep their order.
    let mut timeline: Vec<(f64, usize, usize)> = fingers
        .iter()
        .enumerate()
        .flat_map(|(f, finger)| (0..finger.points.len()).map(move |i| (finger.points[i][2], f, i)))
        .collect();
    timeline.sort_by(|a, b| a.0.total_cmp(&b.0));
    let fresh = fingers.iter().all(|finger| !finger.continued);
    let started = std::time::Instant::now();
    let mut trackers: Vec<xcomponent::Velocity> = fingers
        .iter()
        .map(|_| xcomponent::Velocity::default())
        .collect();
    let mut events = 0;
    for (n, &(at, f, i)) in timeline.iter().enumerate() {
        let finger = &fingers[f];
        let [x, y, _] = finger.points[i];
        let due = std::time::Duration::from_secs_f64(at.max(0.0) / 1000.0);
        if let Some(wait) = due.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
        let last = i + 1 == finger.points.len();
        let ending = match end {
            TouchEnd::Up => Some(PointerPhase::Up),
            TouchEnd::Cancel => Some(PointerPhase::Cancel),
            TouchEnd::Hold => None,
        };
        // A one-point path (a tap) goes down and ends on the same sample.
        let phases: Vec<PointerPhase> = match (i == 0 && !finger.continued, last) {
            (true, true) => std::iter::once(PointerPhase::Down).chain(ending).collect(),
            (true, false) => vec![PointerPhase::Down],
            (false, true) => vec![ending.unwrap_or(PointerPhase::Move)],
            (false, false) => vec![PointerPhase::Move],
        };
        let (x, y) = (x as f32 * scale, y as f32 * scale);
        // Scheduled times, not delivery times: main-thread latency must not bend the authored velocity.
        trackers[f].add((at * 1e6) as i64, x, y);
        for (k, phase) in phases.into_iter().enumerate() {
            let velocity = if phase == PointerPhase::Up {
                trackers[f].estimate()
            } else {
                [0.0; 2]
            };
            let planned = started + due;
            let id = finger.id;
            let begins = fresh && n == 0 && k == 0;
            dispatch::run_on_main(move || {
                pages::with(token, |host| {
                    if begins {
                        host.adapter().begin_gesture();
                    }
                    // Planned, not delivered: a busy main thread counts against input latency.
                    host.input_age(planned.elapsed().as_micros() as u64);
                    host.pointer(Pointer {
                        phase,
                        id,
                        x,
                        y,
                        slop: INJECTED_SLOP_VP * scale,
                        velocity,
                        min_fling: INJECTED_MIN_FLING_VP * scale,
                        ..Pointer::default()
                    });
                })
            })
            .flatten()
            .ok_or("page is not active")?;
            events += 1;
        }
    }
    Ok(events)
}

/// Runs wheel steps on page `token` at `at` (logical pixels), one per frame: `steps` are points,
/// positive toward the bottom and the right. `phased` sends a touchpad's began, changed and
/// ended run in pixels, otherwise mouse notches. Blocking; never on the main thread.
pub fn inject_wheel(
    token: i64,
    at: [f64; 2],
    steps: &[[f64; 2]],
    ctrl: bool,
    phased: bool,
) -> Result<u32, String> {
    use lingxia_view::interaction::view::{Modifiers, Wheel, WheelPhase};
    const NOTCH_POINTS: f64 = 48.0;
    let scale =
        dispatch::run_on_main(move || pages::with(token, |host| host.adapter().placement().0))
            .flatten()
            .ok_or("page is not active")?;
    let modifiers = Modifiers {
        ctrl,
        ..Modifiers::default()
    };
    let (x, y) = (at[0] as f32 * scale, at[1] as f32 * scale);
    let started = std::time::Instant::now();
    let count = steps.len() + usize::from(phased);
    for n in 0..count {
        let due = std::time::Duration::from_millis(16 * n as u64);
        if let Some(wait) = due.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
        let [dx, dy] = steps.get(n).copied().unwrap_or([0.0; 2]);
        // The core takes positive deltas toward the start of the axis.
        let (dx, dy, phase) = if phased {
            let phase = match n {
                0 => WheelPhase::Began,
                n if n == steps.len() => WheelPhase::Ended,
                _ => WheelPhase::Changed,
            };
            (-dx as f32 * scale, -dy as f32 * scale, phase)
        } else {
            (
                (-dx / NOTCH_POINTS) as f32,
                (-dy / NOTCH_POINTS) as f32,
                WheelPhase::Discrete,
            )
        };
        dispatch::run_on_main(move || {
            pages::with(token, |host| {
                host.wheel(Wheel {
                    x,
                    y,
                    dx,
                    dy,
                    precise: phased,
                    phase,
                    modifiers,
                    touchpad_pinch: false,
                })
            })
        })
        .flatten()
        .ok_or("page is not active")?;
    }
    Ok(count as u32)
}

/// Process background or memory pressure: drop caches held for future frames.
pub fn release_transient() {
    lingxia_view::renderer::cpu::PageScratch::release_all();
    #[cfg(feature = "gpu")]
    render::run(lingxia_view::renderer::surfaces::release_transient);
}

/// A key moved ArkUI focus to page `token`: keyboard focus walks into it. Main thread only.
pub fn focus_by_key(token: i64) {
    xcomponent::focus::by_key(token);
}

/// What covered the pages is gone: the one whose editor is connected takes the hardware keys back.
/// Main thread only.
pub fn return_focus() {
    let page = ime::connected();
    if let Some((page, node)) = page.and_then(|page| Some((page, pages::node(page)?))) {
        xcomponent::take_focus(page, node);
    }
}

/// The localized phrases the accessibility provider speaks, a JSON object by phrase name;
/// ArkTS reads them from resources.
pub fn set_accessibility_strings(phrases: &str) {
    accessibility::set_strings(accessibility::Phrases::from_json(phrases));
}

/// Main thread: a host gesture above the pages (a sheet drag) took the touches; every page
/// ends the pointers it tracks as cancels.
pub fn cancel_touches() {
    for host in pages::all() {
        xcomponent::cancel_touches(&host);
    }
}

/// A drag an embedded `<webview>` yielded at its page's edge, which the page takes from where
/// the finger went down: `phase` 0 down, 1 move, 2 up, 3 cancel; page vp and vp/s. Main thread.
pub fn web_handoff(token: i64, phase: u8, point: [f32; 2], velocity: [f32; 2]) {
    use lingxia_view::interaction::view::{Pointer, PointerPhase};
    pages::with(token, |host| {
        let scale = host.adapter().placement().0;
        let phase = match phase {
            0 => PointerPhase::Down,
            1 => PointerPhase::Move,
            2 => PointerPhase::Up,
            _ => PointerPhase::Cancel,
        };
        if phase == PointerPhase::Down {
            host.adapter().begin_gesture();
            host.hover(None);
        }
        host.pointer(Pointer {
            phase,
            x: point[0] * scale,
            y: point[1] * scale,
            slop: xcomponent::SLOP_VP * scale,
            velocity: if phase == PointerPhase::Up {
                [velocity[0] * scale, velocity[1] * scale]
            } else {
                [0.0; 2]
            },
            min_fling: xcomponent::MIN_FLING_VP * scale,
            ..Pointer::default()
        });
    });
}

/// Any thread: deliver an embedded `<webview>` event or readiness flag to `token`'s host.
pub fn webview_event(token: i64, web_id: String, event: lingxia_view::WebViewInbound) {
    dispatch::post_main(Box::new(move || {
        pages::with(token, |host| host.webview_event(web_id, event));
    }));
}

/// The page's visible area `[left, top, width, height]` in logical pixels.
pub fn page_viewport(token: i64) -> Option<[f64; 4]> {
    dispatch::run_on_main(move || {
        pages::with(token, |host| {
            let adapter = host.adapter();
            let (scale, _) = adapter.placement();
            let (w, h) = adapter.extent();
            [0.0, 0.0, f64::from(w / scale), f64::from(h / scale)]
        })
    })
    .flatten()
}

/// The newest frame page `token` showed, for a window screenshot: the window snapshot leaves
/// XComponent surfaces out. Read on the render thread when GPU-backed, or from CPU scratch.
pub fn frame(token: i64) -> Option<(u32, u32, Vec<u8>)> {
    #[cfg(feature = "gpu")]
    if let Some(id) = dispatch::run_on_main(move || {
        pages::with(token, |host| {
            host.adapter()
                .gpu
                .load(std::sync::atomic::Ordering::Acquire)
        })
    })
    .flatten()
    .filter(|id| *id != 0)
    {
        return crate::render::run_now(move || lingxia_view::renderer::surfaces::readback(id))?
            .ok()
            .flatten();
    }
    let scratch_id =
        dispatch::run_on_main(move || pages::with(token, |host| host.adapter().scratch.id()))
            .flatten()?;
    lingxia_view::renderer::cpu::PageScratch::frame(scratch_id)
}

/// One GPU page: its host, and once mounted, its XComponent node.
pub struct Page {
    token: i64,
}

impl Page {
    /// Pages with the same `worker` key share one View isolate.
    pub fn new(
        token: i64,
        shell: Arc<dyn Shell>,
        worker: &str,
        logic: bool,
    ) -> Result<Self, String> {
        lingxia_view::text::fonts::set_system_fonts(fonts::system_fonts);
        #[cfg(feature = "gpu")]
        video::install();
        lingxia_view::audio::install_output(audio::open);
        let worker = ViewWorker::shared(worker)?;
        let host = ViewHost::new(HarmonyAdapter::new(token, shell), worker, logic);
        let _ = host.adapter().host.set(host.downgrade());
        pages::insert(token, host);
        Ok(Self { token })
    }

    pub fn token(&self) -> i64 {
        self.token
    }

    /// A window overlay: frames are clear wherever the page draws nothing. Before `mount`.
    pub fn set_see_through(&self) {
        pages::with(self.token, |host| {
            host.adapter()
                .see_through
                .store(true, std::sync::atomic::Ordering::Relaxed)
        });
    }

    /// The host shows a picture over the page: see [`ViewHost::cover`].
    pub fn cover(&self) {
        pages::with(self.token, |host| host.cover());
    }

    /// Runs `work` on this page's host.
    pub fn with_host<T>(&self, work: impl FnOnce(&ViewHost<HarmonyAdapter>) -> T) -> Option<T> {
        pages::with(self.token, work)
    }

    /// Creates the page's XComponent node in the ArkTS `NodeContent` passed as `content`.
    ///
    /// # Safety
    /// `env` must be the main thread's environment and `content` a `NodeContent` value in it.
    pub unsafe fn mount(
        &self,
        env: napi_sys_ohos::napi_env,
        content: napi_sys_ohos::napi_value,
    ) -> Result<(), String> {
        let mut handle = std::ptr::null_mut();
        // SAFETY: the caller's live env and value.
        let code = unsafe { sys::OH_ArkUI_GetNodeContentFromNapiValue(env, content, &mut handle) };
        if code != 0 || handle.is_null() {
            return Err(format!("VIEW_SURFACE: not a NodeContent ({code})"));
        }
        let texture =
            pages::with(self.token, |host| host.adapter().wants_texture()).unwrap_or(false);
        let node = xcomponent::Node::mount(self.token, handle, texture)?;
        pages::mounted(self.token, node);
        Ok(())
    }

    /// The page's measurement after layout, an avoid-area or a configuration change;
    /// `origin` is its top-left on screen in device pixels.
    pub fn measured(&self, facts: DeviceFacts, origin: [f32; 2]) {
        pages::with(self.token, |host| {
            let adapter = host.adapter();
            *adapter.origin.lock().unwrap_or_else(|p| p.into_inner()) = origin;
            let changed = {
                let mut current = adapter.facts.lock().unwrap_or_else(|p| p.into_inner());
                let changed = current.as_ref() != Some(&facts);
                *current = Some(facts);
                changed
            };
            if changed {
                host.environment_changed();
            }
        });
    }

    /// Whether a rightward drag from a screen point (device pixels) would scroll the page.
    pub fn scrolls_right_at(&self, screen: [f32; 2]) -> bool {
        pages::with(self.token, |host| {
            let (_, origin) = host.adapter().placement();
            let local = [screen[0] - origin[0], screen[1] - origin[1]];
            host.webview_at(local).is_some() || host.can_scroll_horizontally_at(local, -1)
        })
        .unwrap_or(false)
    }

    /// Whether a pinch, or a pen beside other contacts, is under way on the page.
    pub fn holds_touches(&self) -> bool {
        pages::with(self.token, |host| host.holds_touches()).unwrap_or(false)
    }

    /// Credential field `identity`'s autofill proxy now holds `text` (typed or filled).
    pub fn autofill_text(&self, identity: &str, text: &str) {
        ime::proxy_text(self.token, identity, text);
    }

    /// The return key in credential field `identity`'s autofill proxy.
    pub fn autofill_submit(&self, identity: &str) {
        ime::proxy_submit(self.token, identity);
    }

    /// Whether a keyboard that hides now comes back at once for another editor.
    pub fn keyboard_returns(&self) -> bool {
        ime::keyboard_returns(self.token)
    }

    /// Credential field `identity`'s autofill proxy lost the keyboard.
    pub fn autofill_blurred(&self, identity: &str) {
        ime::proxy_blurred(self.token, identity);
    }

    /// A selection handle dragged to a page point (vp): the selection end `which` follows it.
    pub fn move_text_selection(&self, which: u8, point: [f32; 2]) {
        use lingxia_view::interaction::chrome::{ChromeNode, drag_point};
        pages::with(self.token, |host| {
            let Some((identity, json)) = host.adapter().selection() else {
                return;
            };
            let Some(drag) = ChromeNode::parse(&json)
                .ok()
                .and_then(|node| drag_point(&node, f64::from(point[0]), f64::from(point[1])))
            else {
                return;
            };
            if drag.visible {
                host.move_text_selection(identity, which.min(1), drag.point.map(|v| v as f32));
            }
        });
    }

    /// The person closed the text menu.
    pub fn text_menu_dismissed(&self) {
        pages::with(self.token, |host| {
            host.adapter().menu_closed();
            host.text_menu_dismissed();
        });
    }

    /// An action of the text menu; false when nothing takes it.
    pub fn text_menu_action(&self, action: lingxia_view::session::host::MenuAction) -> bool {
        // The core runs a static text's and closes the menu over an editor.
        pages::with(self.token, |host| host.text_menu_action(action)) == Some(true)
            || ime::menu(self.token, action)
    }

    /// A file drag moved to a virtual-pixel point of the page, or left it (`None`). True when an
    /// `onDrop` element there takes a drop.
    pub fn file_drag(&self, point: Option<[f32; 2]>) -> bool {
        self.with_host(|host| {
            let scale = host.adapter().placement().0;
            // Blocked mid-drag: the target it lit stops looking like one.
            host.file_drag(
                point
                    .filter(|_| !host.input_blocked())
                    .map(|[x, y]| [x * scale, y * scale]),
            )
        })
        .unwrap_or(false)
    }

    /// Files dropped at a virtual-pixel point; `drop` is the frame contract's `FileDrop`.
    pub fn file_drop(&self, [x, y]: [f32; 2], drop: &str) {
        self.with_host(|host| {
            let scale = host.adapter().placement().0;
            if let Err(error) = host.file_drop([x * scale, y * scale], drop) {
                log::warn!(target: "lingxia_view", "file drop: {error}");
            }
        });
    }

    /// A handle was grabbed or let go; the core hides the text menu meanwhile.
    pub fn text_handle_drag(&self, active: bool) {
        pages::with(self.token, |host| host.text_handle_drag(active));
    }

    /// Hidden but kept: the presenter drops its render targets; the surface keeps its frame.
    pub fn trim_surface(&self) {
        #[cfg(feature = "gpu")]
        {
            let id = pages::with(self.token, |host| {
                host.adapter()
                    .gpu
                    .load(std::sync::atomic::Ordering::Acquire)
            })
            .unwrap_or(0);
            if id != 0 {
                lingxia_view::renderer::beneath::trim(id, move || {
                    crate::render::run(move || lingxia_view::renderer::surfaces::trim(id));
                });
            }
        }
        pages::with(self.token, |host| host.adapter().scratch.release());
    }

    /// The newest frame as a PNG, for automation screenshots.
    pub fn screenshot_png(&self) -> Result<Option<Vec<u8>>, String> {
        #[cfg(feature = "gpu")]
        {
            let id = pages::with(self.token, |host| {
                host.adapter()
                    .gpu
                    .load(std::sync::atomic::Ordering::Acquire)
            })
            .unwrap_or(0);
            if id != 0 {
                // GL work stays on the render thread.
                return crate::render::run_now(move || {
                    lingxia_view::renderer::surfaces::screenshot_png(id)
                })
                .unwrap_or(Ok(None));
            }
        }
        let Some(scratch_id) = pages::with(self.token, |host| host.adapter().scratch.id()) else {
            return Ok(None);
        };
        lingxia_view::renderer::cpu::PageScratch::screenshot_png(scratch_id)
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        lingxia_view::renderer::beneath::gone(self.token);
        let (host, node) = pages::remove(self.token);
        let Some(host) = host else {
            return;
        };
        // A late frame of a leaving page can reconnect its editor; the keyboard must not outlive it.
        ime::reset(self.token);
        host.dispose();
        #[cfg(feature = "gpu")]
        {
            let surfaces = host.adapter().release_gpu();
            if node.is_some() || !surfaces.is_empty() {
                // Even with no presenter yet, a bind can be configuring this node's swapchain.
                // Wait for it to see the released landing before destroying the window.
                crate::render::run_now(move || {
                    for surface in surfaces {
                        lingxia_view::renderer::surfaces::suspend(surface);
                        lingxia_view::renderer::surfaces::detach(surface);
                    }
                });
            }
        }
        // Dropping the node destroys its window, so it goes after the swapchain.
        drop(node);
    }
}
