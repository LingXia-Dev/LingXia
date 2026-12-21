//! Touch gestures for automation on HarmonyOS. A window gesture goes into the app's own
//! window as real touches ("window" delivery, routed by ArkUI). A page gesture goes straight
//! to the page's own touch handling ("view" delivery) through the driver the page host
//! installs: GPU pages take timed touches.
use super::app::Platform;
use crate::traits::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureDelivery,
    GestureEnd, GestureInput, GesturePoint, GestureShape, GestureTarget, HostCapability,
    InputReceiver, NativeGesture, PullRefreshIndicator, Receiver, WindowFrame, tap_as_presses,
};
use async_trait::async_trait;
use lingxia_error::Error;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Delivers touches to the page a webtag names; installed by the page host.
pub trait GestureDriver: Send + Sync + 'static {
    /// Blocking: runs the timed `paths` (page CSS pixels), one finger each and all together,
    /// and returns the events sent and the held finger, if `end` is `Hold`. `finger` continues
    /// an earlier held finger along the one path; only one path can be held.
    fn perform(
        &self,
        app_id: &str,
        webtag: &str,
        paths: &[Vec<GesturePoint>],
        end: GestureEnd,
        finger: Option<u64>,
    ) -> Result<(u32, Option<u64>), String>;
    /// Blocking: wheel `steps` in page CSS pixels at `at`, one per frame; `phased` as a
    /// touchpad's scroll, otherwise mouse notches. Returns the events sent.
    fn wheel(
        &self,
        app_id: &str,
        webtag: &str,
        at: [f64; 2],
        steps: &[[f64; 2]],
        ctrl: bool,
        phased: bool,
    ) -> Result<u32, String>;
    /// The page's visible area `[left, top, width, height]` in page CSS pixels.
    fn viewport(&self, app_id: &str, webtag: &str) -> Result<[f64; 4], String>;
}

static DRIVER: OnceLock<Arc<dyn GestureDriver>> = OnceLock::new();

/// A pinch or wheel resolves after the page heard its end; the core ends a wheel gesture
/// 150 ms after its last event.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(200);

/// Install the gesture driver; the first call wins.
pub fn set_gesture_driver(driver: Arc<dyn GestureDriver>) {
    let _ = DRIVER.set(driver);
}

/// Each app's presented page and its pull-to-refresh indicator, as the shell last drew them.
type Indicators = HashMap<String, (String, Option<PullRefreshIndicator>)>;
static INDICATORS: Mutex<Option<Indicators>> = Mutex::new(None);

/// Record the indicator of `app_id`'s presented page; `None` when that page has none.
pub fn set_refresh_indicator(app_id: &str, webtag: &str, indicator: Option<PullRefreshIndicator>) {
    INDICATORS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_default()
        .insert(app_id.to_owned(), (webtag.to_owned(), indicator));
}

/// The host's own overlays (toast, modal, action sheet) and tab bar items: the only chrome Harmony
/// can read. Keys name the element to the shell; bounds are vp.
static OVERLAYS: Mutex<Vec<(String, ChromeElement)>> = Mutex::new(Vec::new());
/// Overlays the shell has put up that have not laid out their elements yet.
static PENDING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The shell's report: its elements, and overlays still laying out (an older shell sends the
/// bare list).
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum OverlayReport {
    Pending {
        elements: Vec<Overlay>,
        #[serde(default)]
        pending: usize,
    },
    Bare(Vec<Overlay>),
}

#[derive(serde::Deserialize)]
struct Overlay {
    key: String,
    label: String,
    role: String,
    bounds: [f64; 4],
    #[serde(default = "window_scope")]
    scope: String,
    #[serde(default)]
    selected: bool,
}

fn window_scope() -> String {
    "window".into()
}

/// Replace the overlay elements with the shell's `[{key,label,role,bounds}]`.
pub fn set_host_overlays(elements: &str) {
    let Ok(report) = serde_json::from_str::<OverlayReport>(elements) else {
        log::warn!("host overlays: unreadable report");
        return;
    };
    let (elements, pending) = match report {
        OverlayReport::Pending { elements, pending } => (elements, pending),
        OverlayReport::Bare(elements) => (elements, 0),
    };
    PENDING.store(pending, std::sync::atomic::Ordering::Release);
    *OVERLAYS.lock().unwrap_or_else(|p| p.into_inner()) = elements
        .into_iter()
        .map(|o| {
            let element = ChromeElement {
                label: o.label,
                role: o.role,
                scope: o.scope,
                selected: o.selected,
                bounds: o.bounds,
            };
            (o.key, element)
        })
        .collect();
}

/// The app window a real touch at a window point reaches, as the shell reports it.
#[derive(serde::Deserialize)]
struct InputWindow {
    /// The window's id for injection.
    id: i32,
    /// The window's origin in the main window, in px.
    left: f64,
    top: f64,
    /// px per window point (vp).
    density: f64,
    /// The main window's origin on the display, in px.
    #[serde(rename = "displayLeft")]
    display_left: f64,
    #[serde(rename = "displayTop")]
    display_top: f64,
}

/// Ask the shell `method` with `args`; it answers through the native callback.
async fn ask_shell(method: &'static str, args: Vec<String>) -> Result<String, Error> {
    crate::rt::native_call(move |callback_id| {
        let callback_id = callback_id.to_string();
        let mut forwarded: Vec<&str> = args.iter().map(String::as_str).collect();
        forwarded.push(&callback_id);
        lingxia_messaging::arkts::call_arkts(method, &forwarded)
            .map_err(|e| Error::internal(format!("{method}: {e}")))
    })
    .await
}

async fn input_window_at(x: f64, y: f64) -> Result<InputWindow, Error> {
    let answer = ask_shell("inputWindowAt", vec![x.to_string(), y.to_string()]).await?;
    serde_json::from_str(&answer).map_err(|e| Error::internal(format!("input window: {e}")))
}

mod inject {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    pub(super) const DOWN: i32 = 1;
    pub(super) const MOVE: i32 = 2;
    pub(super) const UP: i32 = 3;

    #[link(name = "ohinput")]
    unsafe extern "C" {
        fn OH_Input_CreateTouchEvent() -> *mut c_void;
        fn OH_Input_DestroyTouchEvent(event: *mut *mut c_void);
        fn OH_Input_SetTouchEventAction(event: *mut c_void, action: i32);
        fn OH_Input_SetTouchEventFingerId(event: *mut c_void, id: i32);
        fn OH_Input_SetTouchEventDisplayX(event: *mut c_void, x: i32);
        fn OH_Input_SetTouchEventDisplayY(event: *mut c_void, y: i32);
        fn OH_Input_SetTouchEventActionTime(event: *mut c_void, time: i64);
        fn OH_Input_SetTouchEventWindowId(event: *mut c_void, id: i32);
    }

    type InjectFn = unsafe extern "C" fn(i32, *mut c_void, i32, i32) -> i32;

    /// `OH_WindowManager_InjectTouchEvent` (API 20), looked up at run time so the library
    /// still loads on an older system.
    fn injector() -> Option<InjectFn> {
        static INJECT: OnceLock<Option<usize>> = OnceLock::new();
        let address = *INJECT.get_or_init(|| unsafe {
            let lib = libc::dlopen(c"libnative_window_manager.so".as_ptr(), libc::RTLD_NOW);
            if lib.is_null() {
                return None;
            }
            let symbol = libc::dlsym(lib, c"OH_WindowManager_InjectTouchEvent".as_ptr());
            (!symbol.is_null()).then_some(symbol as usize)
        });
        address.map(|address| unsafe { std::mem::transmute::<usize, InjectFn>(address) })
    }

    /// One touch event into `window` at its own px `(x, y)`, at display px `(dx, dy)`.
    pub(super) fn touch(
        window: i32,
        action: i32,
        (x, y): (i32, i32),
        (dx, dy): (i32, i32),
    ) -> Result<(), String> {
        let inject = injector().ok_or("window touch injection needs HarmonyOS API 20")?;
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
        let micros = now.tv_sec * 1_000_000 + now.tv_nsec / 1_000;
        unsafe {
            let mut event = OH_Input_CreateTouchEvent();
            if event.is_null() {
                return Err("could not make a touch event".into());
            }
            OH_Input_SetTouchEventAction(event, action);
            OH_Input_SetTouchEventFingerId(event, 0);
            OH_Input_SetTouchEventDisplayX(event, dx);
            OH_Input_SetTouchEventDisplayY(event, dy);
            OH_Input_SetTouchEventActionTime(event, micros);
            OH_Input_SetTouchEventWindowId(event, window);
            let code = inject(window, event, x, y);
            OH_Input_DestroyTouchEvent(&mut event);
            if code == 0 {
                Ok(())
            } else {
                Err(format!("window touch injection failed ({code})"))
            }
        }
    }
}

/// A one-finger window gesture through the window's own input dispatch: ArkUI routes it as
/// a real touch, to chrome, overlays and pages alike.
async fn window_touch(
    points: Vec<GesturePoint>,
    end: GestureEnd,
) -> Result<AppGestureResult, Error> {
    if end != GestureEnd::Up {
        return Err(Error::not_supported(
            "a held window finger on HarmonyOS; lift it in the same gesture",
        ));
    }
    let first = *points
        .first()
        .ok_or_else(|| Error::invalid_arg("a gesture needs a point"))?;
    let duration_ms = points.last().map_or(0.0, |p| p.at_ms);
    let window = input_window_at(first.x, first.y).await?;
    let events = tokio::task::spawn_blocking(move || -> Result<u32, Error> {
        let started = std::time::Instant::now();
        let last = points.len() - 1;
        for (index, point) in points.iter().enumerate() {
            let due = std::time::Duration::from_secs_f64(point.at_ms.max(0.0) / 1000.0);
            if let Some(wait) = due.checked_sub(started.elapsed()) {
                std::thread::sleep(wait);
            }
            let action = match index {
                0 => inject::DOWN,
                i if i == last => inject::UP,
                _ => inject::MOVE,
            };
            let (px, py) = (point.x * window.density, point.y * window.density);
            let local = (
                (px - window.left).round() as i32,
                (py - window.top).round() as i32,
            );
            let display = (
                (window.display_left + px).round() as i32,
                (window.display_top + py).round() as i32,
            );
            inject::touch(window.id, action, local, display).map_err(Error::internal)?;
            // A tap is down then up: one point gives both.
            if last == 0 {
                inject::touch(window.id, inject::UP, local, display).map_err(Error::internal)?;
            }
        }
        Ok(points.len().max(2) as u32)
    })
    .await
    .map_err(|e| Error::internal(format!("gesture worker: {e}")))??;
    Ok(AppGestureResult {
        input: GestureInput::Touch,
        delivered: GestureDelivery::Window,
        events,
        duration_ms,
        finger: None,
    })
}

fn driver() -> Result<Arc<dyn GestureDriver>, Error> {
    DRIVER
        .get()
        .cloned()
        .ok_or_else(|| Error::not_supported("gestures need a page host"))
}

/// Wheel steps straight into the page: notches, or a touchpad's phased scroll.
async fn wheel(
    request: AppGestureRequest,
    at: [f64; 2],
    ctrl: bool,
    phased: bool,
) -> Result<AppGestureResult, Error> {
    if request.finger.is_some() {
        return Err(Error::invalid_arg("a wheel has no finger to continue"));
    }
    let input = if phased {
        GestureInput::Trackpad
    } else {
        GestureInput::Mouse
    };
    if let Some(asked) = request.input
        && asked != input
    {
        return Err(Error::not_supported(format!(
            "{asked:?} wheels are not available on HarmonyOS; a mouse sends notches and a trackpad a phased scroll"
        )));
    }
    let steps = request.shape.wheel_steps().map_err(Error::invalid_arg)?;
    let driver = driver()?;
    let (app_id, webtag) = page(request.target)?;
    let duration_ms = 16.0 * steps.len() as f64;
    let events = tokio::task::spawn_blocking(move || {
        driver.wheel(&app_id, &webtag, at, &steps, ctrl, phased)
    })
    .await
    .map_err(|e| Error::internal(format!("gesture worker: {e}")))?
    .map_err(Error::internal)?;
    tokio::time::sleep(SETTLE).await;
    Ok(AppGestureResult {
        input,
        delivered: GestureDelivery::View,
        events,
        duration_ms,
        finger: None,
    })
}

fn page(target: GestureTarget) -> Result<(String, String), Error> {
    match target {
        GestureTarget::Page { app_id, webtag, .. } => Ok((app_id, webtag)),
        GestureTarget::Window { .. } => Err(Error::not_supported(
            "window gestures need system input injection, which HarmonyOS keeps from apps",
        )),
    }
}

#[async_trait]
impl NativeGesture for Platform {
    fn gesture_inputs(&self) -> Vec<GestureInput> {
        if DRIVER.get().is_some() {
            vec![GestureInput::Touch]
        } else {
            Vec::new()
        }
    }

    // Touches go straight to the page, so ArkUI chrome and `Refresh` never see them. Chrome
    // reads only the host's own overlays (toast, modal, recovery), at window scope.
    fn host_capabilities(&self) -> Vec<HostCapability> {
        vec![HostCapability::Chrome, HostCapability::RefreshIndicator]
    }

    // ArkWeb takes no injected touches.
    fn webview_page_gestures(&self) -> bool {
        false
    }

    async fn perform_app_gesture(
        &self,
        request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error> {
        if let GestureShape::Wheel {
            at, ctrl, phased, ..
        } = request.shape
        {
            return wheel(request, at, ctrl, phased).await;
        }
        if matches!(request.shape, GestureShape::Tap { .. }) {
            return tap_as_presses(request, |press| self.perform_app_gesture(press)).await;
        }
        if let Some(input) = request.input
            && input != GestureInput::Touch
        {
            return Err(Error::not_supported(format!(
                "{input:?} gestures are not available on HarmonyOS; use touch"
            )));
        }
        if matches!(request.target, GestureTarget::Window { .. }) {
            if request.finger.is_some() {
                return Err(Error::invalid_arg("a window gesture has no held finger"));
            }
            let points = request.shape.points().map_err(Error::invalid_arg)?;
            return window_touch(points, request.end).await;
        }
        let driver = driver()?;
        let (app_id, webtag) = page(request.target)?;
        let paths: Vec<Vec<GesturePoint>> = match &request.shape {
            GestureShape::Pinch { .. } => {
                if request.finger.is_some() || request.end == GestureEnd::Hold {
                    return Err(Error::invalid_arg(
                        "a pinch puts down and lifts its own two fingers; hold single fingers for the raw form",
                    ));
                }
                request
                    .shape
                    .pinch_paths()
                    .map_err(Error::invalid_arg)?
                    .into()
            }
            shape => vec![shape.points().map_err(Error::invalid_arg)?],
        };
        let duration_ms = paths
            .iter()
            .filter_map(|path| path.last())
            .map(|p| p.at_ms)
            .fold(0.0, f64::max);
        let (end, finger) = (request.end, request.finger);
        let pinch = paths.len() > 1;
        let (events, finger) = tokio::task::spawn_blocking(move || {
            driver.perform(&app_id, &webtag, &paths, end, finger)
        })
        .await
        .map_err(|e| Error::internal(format!("gesture worker: {e}")))?
        .map_err(Error::internal)?;
        if pinch {
            tokio::time::sleep(SETTLE).await;
        }
        Ok(AppGestureResult {
            input: GestureInput::Touch,
            delivered: GestureDelivery::View,
            events,
            duration_ms,
            finger,
        })
    }

    async fn gesture_viewport(&self, target: GestureTarget) -> Result<[f64; 4], Error> {
        // Reading a size injects nothing: a phone's window is the display, in the vp overlay
        // bounds use.
        if matches!(target, GestureTarget::Window { .. }) {
            let screen = crate::traits::device::NativeDevice::screen_info(self);
            return Ok([0.0, 0.0, screen.width, screen.height]);
        }
        let driver = driver()?;
        let (app_id, webtag) = page(target)?;
        tokio::task::spawn_blocking(move || driver.viewport(&app_id, &webtag))
            .await
            .map_err(|e| Error::internal(format!("gesture worker: {e}")))?
            .map_err(Error::internal)
    }

    async fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        let indicators = INDICATORS.lock().unwrap_or_else(|p| p.into_inner());
        match indicators.as_ref().and_then(|all| all.get(app_id)) {
            Some((shown, indicator)) if shown == webtag => Ok(indicator.clone()),
            Some(_) => Err(Error::internal(format!(
                "page {webtag} is not the presented page"
            ))),
            None => Ok(None),
        }
    }

    // Only what the shell reports is readable: its overlays, tab bar, nav bar and capsule buttons.
    async fn chrome_elements(&self, scope: Option<String>) -> Result<Vec<ChromeElement>, Error> {
        if let Some(other) = scope
            .as_deref()
            .filter(|s| !matches!(*s, "window" | "tabBar" | "navigationBar" | "capsule"))
        {
            return Err(Error::not_supported(format!(
                "HarmonyOS reads only the host's overlays, tab bar, nav bar and capsule, not {other}"
            )));
        }
        // An overlay the shell has put up (a recovery panel) is read once it has laid out, not
        // as a screen without it.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while PENDING.load(std::sync::atomic::Ordering::Acquire) > 0
            && std::time::Instant::now() < until
        {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        Ok(OVERLAYS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter(|(_, e)| scope.as_deref().is_none_or(|s| s == e.scope))
            .map(|(_, e)| e.clone())
            .collect())
    }

    // A page's CSS px are the window's vp; it sits where ArkUI last laid it out.
    async fn gesture_window_frame(&self, target: GestureTarget) -> Result<WindowFrame, Error> {
        let origin = match target {
            GestureTarget::Window { .. } => [0.0, 0.0],
            GestureTarget::Page { webtag, .. } => {
                let answer = ask_shell("gpuPageWindowOrigin", vec![webtag.clone()]).await?;
                serde_json::from_str::<[f64; 2]>(&answer).map_err(|_| {
                    Error::not_supported(format!("page {webtag} is not a laid-out GPU page"))
                })?
            }
        };
        Ok(WindowFrame {
            window_id: "main".to_string(),
            origin,
            scale: [1.0, 1.0],
        })
    }

    async fn input_receiver(
        &self,
        target: GestureTarget,
        at: [f64; 2],
    ) -> Result<InputReceiver, Error> {
        let frame = self.gesture_window_frame(target).await?;
        let (x, y) = frame.window_point(at[0], at[1]);
        let answer = ask_shell("inputReceiverAt", vec![x.to_string(), y.to_string()]).await?;
        let mut reply: serde_json::Value = serde_json::from_str(&answer)
            .map_err(|e| Error::internal(format!("input receiver: {e}")))?;
        let point = |value: &serde_json::Value| -> Option<[f64; 2]> {
            let p = value.as_array()?;
            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
        };
        let receiver = if reply["receiver"]["kind"] == "webview" {
            Receiver::web_view(reply["receiver"]["webtag"].as_str().unwrap_or_default())
        } else {
            serde_json::from_value(reply["receiver"].take())
                .map_err(|e| Error::internal(format!("input receiver: {e}")))?
        };
        Ok(InputReceiver {
            window_point: [x, y],
            local_point: point(&reply["localPoint"]),
            receiver,
        })
    }

    // A phone turns with the device: rotate it through the device fixture.
    async fn orient_window(&self, _landscape: bool) -> Result<[f64; 2], Error> {
        Err(Error::not_supported(
            "window orientation on HarmonyOS".to_string(),
        ))
    }

    async fn perform_edge_back(
        &self,
        _window_id: Option<String>,
        _edge: FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        Err(Error::not_supported("edge back on HarmonyOS".to_string()))
    }
}
