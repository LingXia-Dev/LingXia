//! Touch gestures for automation on HarmonyOS. An app cannot inject into the system input
//! dispatcher, so a gesture goes straight to the page's own touch handling ("view"
//! delivery) through the driver the page host installs: GPU pages take timed touches.
use super::app::Platform;
use crate::traits::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureDelivery,
    GestureEnd, GestureInput, GesturePoint, GestureShape, GestureTarget, HostCapability,
    NativeGesture, PullRefreshIndicator, WindowFrame,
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
/// can read, and the only window targets a tap reaches. Keys name the element to the shell; bounds are vp.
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

/// A tap at window point `at` on a host overlay element: the shell runs that element's press.
fn overlay_tap(points: &[GesturePoint], end: GestureEnd) -> Result<AppGestureResult, Error> {
    let unsupported = || {
        Error::not_supported(
            "window gestures reach only the host's own overlays on HarmonyOS; apps cannot inject input",
        )
    };
    let (first, last) = (
        points.first().ok_or_else(unsupported)?,
        points.last().ok_or_else(unsupported)?,
    );
    if end != GestureEnd::Up || (first.x - last.x).hypot(first.y - last.y) > 8.0 {
        return Err(unsupported());
    }
    let key = OVERLAYS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .rev()
        .find(|(_, e)| {
            let [x, y, w, h] = e.bounds;
            last.x >= x && last.x <= x + w && last.y >= y && last.y <= y + h
        })
        .map(|(key, _)| key.clone())
        .ok_or_else(unsupported)?;
    lingxia_messaging::arkts::call_arkts("hostOverlayPress", &[&key])
        .map_err(|e| Error::internal(format!("host overlay press: {e}")))?;
    Ok(AppGestureResult {
        input: GestureInput::Touch,
        delivered: GestureDelivery::View,
        events: 2,
        duration_ms: last.at_ms,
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
        if let Some(input) = request.input
            && input != GestureInput::Touch
        {
            return Err(Error::not_supported(format!(
                "{input:?} gestures are not available on HarmonyOS; use touch"
            )));
        }
        if matches!(request.target, GestureTarget::Window { .. }) {
            let points = request.shape.points().map_err(Error::invalid_arg)?;
            return overlay_tap(&points, request.end);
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

    // Only what the shell reports is readable: its overlays, the tab bar and the nav bar buttons.
    async fn chrome_elements(&self, scope: Option<String>) -> Result<Vec<ChromeElement>, Error> {
        if let Some(other) = scope
            .as_deref()
            .filter(|s| !matches!(*s, "window" | "tabBar" | "navigationBar"))
        {
            return Err(Error::not_supported(format!(
                "HarmonyOS reads only the host's overlays, tab bar and nav bar, not {other}"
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

    async fn gesture_window_frame(&self, _target: GestureTarget) -> Result<WindowFrame, Error> {
        Err(Error::not_supported(
            "HarmonyOS does not map page points into a window".to_string(),
        ))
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
