//! Real pointer gestures: a timed path injected into the host window, so page
//! chrome (pull to refresh, scroll edges, flings, edge back) handles it as it
//! would a user's.
use async_trait::async_trait;
use lingxia_error::Error;
use serde::{Deserialize, Serialize};

/// The device a gesture imitates; `None` in a request picks the platform's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureInput {
    Touch,
    Mouse,
    Trackpad,
}

/// Host automation beyond page gestures; a spec that `requires` one is skipped where it is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostCapability {
    /// [`NativeGesture::chrome_elements`] reads the host's bars and window controls.
    Chrome,
    /// [`NativeGesture::pull_refresh_indicator`] reads a page's pull-to-refresh indicator.
    RefreshIndicator,
    /// Injected input reaches the host's own views around the page: chrome, pull to refresh.
    HostInput,
}

/// Where the gesture lands. Page points are page CSS pixels of the page
/// instance `webtag` names; window points are the window-content unit of
/// [`AppMouseAction`](super::mouse::AppMouseAction).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GestureTarget {
    Page {
        app_id: String,
        webtag: String,
        /// The page's native view where the platform cannot find it by
        /// `webtag` (macOS WebView pages: the `WKWebView`).
        #[serde(default, skip_serializing)]
        view: Option<usize>,
    },
    Window {
        window_id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureEnd {
    /// Lift the pointer at the last point.
    #[default]
    Up,
    /// Cancel the gesture (Android `ACTION_CANCEL`, a cancelled trackpad phase).
    Cancel,
    /// Keep the pointer down; the result's `finger` continues it.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlingDirection {
    Up,
    Down,
    Left,
    Right,
}

/// What the pointer does, before it is expanded into timed points.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GestureShape {
    /// Straight move from `from` to `to` over `duration_ms`, then still for
    /// `hold_ms` so the release carries no velocity.
    Line {
        from: [f64; 2],
        to: [f64; 2],
        duration_ms: f64,
        #[serde(default)]
        steps: Option<u32>,
        #[serde(default)]
        hold_ms: f64,
    },
    /// Released while moving at `velocity` px/s in `direction` (the finger's).
    Fling {
        from: [f64; 2],
        direction: FlingDirection,
        velocity: f64,
    },
    /// The pointer stays at `at` for `duration_ms`.
    Hold { at: [f64; 2], duration_ms: f64 },
    /// `count` quick presses at `at`, which the system counts as one multi-click or
    /// multi-tap: a double click is 2.
    Tap { at: [f64; 2], count: u32 },
    /// Two fingers about `centre`, `from_span` apart, end `to_span` apart with the centre moved
    /// by `pan`; a trackpad sends the system's magnify instead and a mouse Ctrl + wheel.
    Pinch {
        centre: [f64; 2],
        from_span: f64,
        to_span: f64,
        #[serde(default)]
        pan: [f64; 2],
        duration_ms: f64,
    },
    /// A wheel at `at` scrolling `delta` points (positive toward the bottom and the right);
    /// `phased` sends a trackpad's began/changed/ended scroll instead of notches.
    Wheel {
        at: [f64; 2],
        delta: [f64; 2],
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        phased: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppGestureRequest {
    pub target: GestureTarget,
    #[serde(default)]
    pub input: Option<GestureInput>,
    #[serde(default)]
    pub button: super::mouse::AppMouseButton,
    /// A held pointer from an earlier `Hold` result; the shape continues it
    /// without a new down.
    #[serde(default)]
    pub finger: Option<u64>,
    pub shape: GestureShape,
    #[serde(default)]
    pub end: GestureEnd,
}

impl AppGestureRequest {
    pub(crate) fn require_mouse(&mut self, inputs: &[GestureInput]) -> Result<(), Error> {
        if !inputs.contains(&GestureInput::Mouse)
            || self.end == GestureEnd::Cancel
            || self.input.is_some_and(|input| input != GestureInput::Mouse)
            || matches!(
                self.shape,
                GestureShape::Wheel { .. } | GestureShape::Pinch { .. }
            )
        {
            return Err(Error::not_supported(
                "this gesture cannot inject a mouse button",
            ));
        }
        self.input = Some(GestureInput::Mouse);
        Ok(())
    }
}

/// How the events reached the app: `Window` through the platform's input
/// dispatch, `View` straight into the target view's handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureDelivery {
    Window,
    View,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppGestureResult {
    pub input: GestureInput,
    pub delivered: GestureDelivery,
    pub events: u32,
    pub duration_ms: f64,
    /// Set when the request ended with `Hold`.
    pub finger: Option<u64>,
}

/// The view the system gives a touch at a point, as its own input dispatch would choose it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputReceiver {
    /// The point in window points: a [`GestureTarget::Window`] tap there lands where the touch does.
    pub window_point: [f64; 2],
    pub receiver: Receiver,
    /// The point in the receiver's own logical points, when it is a GPU page or the feedback layer:
    /// where its frame is hit-tested.
    pub local_point: Option<[f64; 2]>,
}

/// Who takes a touch. `label` names it for a refusal: a class, a title, a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Receiver {
    /// A page instance's view: one instance, never a path two instances share.
    Page {
        app_id: String,
        page_instance_id: String,
        label: String,
    },
    /// The window feedback layer (toast and dialogs) over `app_id`'s window.
    Feedback {
        app_id: Option<String>,
        label: String,
    },
    /// The host's own chrome: a navigation bar, tab bar, capsule, sidebar.
    Chrome { label: String },
    /// The system's: the keyboard, an alert, a permission sheet, another app.
    System { label: String },
    /// A host view no other kind names (a dimmed backdrop, a native sheet's frame).
    Other { label: String },
}

/// A page's pull-to-refresh indicator; `offset` is page CSS pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PullRefreshIndicator {
    pub phase: String,
    pub offset: f64,
}

/// Host chrome a user can press, found through the host's own view or
/// accessibility tree; `bounds` is `[x, y, width, height]` in window points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChromeElement {
    pub label: String,
    pub role: String,
    /// `tabBar`, `navigationBar`, `capsule`, `sidebar`, `toolbar` or `window`.
    pub scope: String,
    pub selected: bool,
    pub bounds: [f64; 4],
}

/// One timed point; `at_ms` counts from the gesture's first point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GesturePoint {
    pub x: f64,
    pub y: f64,
    pub at_ms: f64,
}

/// Interval between moves when the request names no step count.
pub const FRAME_MS: f64 = 16.0;
const FLING_MS: f64 = 80.0;
/// Points one mouse-wheel notch scrolls, as the View counts it.
pub const WHEEL_NOTCH: f64 = 48.0;
const MAX_POINTS: usize = 2_000;

/// Between one press of a tap and the next: well inside every system's double-click time.
pub const TAP_GAP_MS: u64 = 60;

/// A tap where the page counts the presses itself (touch): `count` whole presses through
/// `press`, `TAP_GAP_MS` apart.
pub async fn tap_as_presses<F, Fut>(
    request: AppGestureRequest,
    mut press: F,
) -> Result<AppGestureResult, Error>
where
    F: FnMut(AppGestureRequest) -> Fut,
    Fut: std::future::Future<Output = Result<AppGestureResult, Error>>,
{
    let (at, count) = request
        .shape
        .taps()
        .ok_or_else(|| Error::invalid_arg("not a tap"))?
        .map_err(Error::invalid_arg)?;
    if request.finger.is_some() || request.end != GestureEnd::Up {
        return Err(Error::invalid_arg("a tap starts and ends its own presses"));
    }
    let started = std::time::Instant::now();
    let mut result = None::<AppGestureResult>;
    for n in 0..count {
        if n > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(TAP_GAP_MS)).await;
        }
        let one = press(AppGestureRequest {
            shape: GestureShape::Hold {
                at,
                duration_ms: 0.0,
            },
            ..request.clone()
        })
        .await?;
        let events = result.as_ref().map_or(0, |r| r.events);
        result = Some(AppGestureResult {
            events: events + one.events,
            ..one
        });
    }
    let mut result = result.ok_or_else(|| Error::invalid_arg("count must be 1, 2 or 3"))?;
    result.duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok(result)
}

impl GestureShape {
    /// A tap's point and press count, checked; `None` for any other shape.
    pub fn taps(&self) -> Option<Result<([f64; 2], u32), String>> {
        let GestureShape::Tap { at, count } = self else {
            return None;
        };
        Some(if !at.iter().all(|v| v.is_finite()) {
            Err("at: coordinates must be finite".into())
        } else if !(1..=3).contains(count) {
            Err("count must be 1, 2 or 3".into())
        } else {
            Ok((*at, *count))
        })
    }

    /// The timed points of the shape, starting at `at_ms = 0`.
    pub fn points(&self) -> Result<Vec<GesturePoint>, String> {
        let finite = |p: &[f64; 2], name: &str| {
            if p.iter().all(|v| v.is_finite()) {
                Ok(())
            } else {
                Err(format!("{name}: coordinates must be finite"))
            }
        };
        let duration = |ms: f64, name: &str| {
            if ms.is_finite() && (0.0..=60_000.0).contains(&ms) {
                Ok(ms)
            } else {
                Err(format!("{name} must be between 0 and 60000 ms"))
            }
        };
        let mut out = Vec::new();
        match self {
            GestureShape::Line {
                from,
                to,
                duration_ms,
                steps,
                hold_ms,
            } => {
                finite(from, "from")?;
                finite(to, "to")?;
                let total = duration(*duration_ms, "durationMs")?;
                let hold = duration(*hold_ms, "hold")?;
                let steps = match steps {
                    Some(0) => return Err("steps must be at least 1".into()),
                    Some(n) => *n as usize,
                    None => ((total / FRAME_MS).ceil() as usize).max(1),
                };
                out.push(point(*from, 0.0));
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    out.push(point(lerp(*from, *to, t), total * t));
                }
                push_hold(&mut out, *to, total, hold);
            }
            GestureShape::Fling {
                from,
                direction,
                velocity,
            } => {
                finite(from, "from")?;
                if !velocity.is_finite() || *velocity <= 0.0 || *velocity > 50_000.0 {
                    return Err("velocity must be between 0 and 50000 px/s".into());
                }
                let travel = velocity * FLING_MS / 1000.0;
                let (dx, dy) = match direction {
                    FlingDirection::Up => (0.0, -travel),
                    FlingDirection::Down => (0.0, travel),
                    FlingDirection::Left => (-travel, 0.0),
                    FlingDirection::Right => (travel, 0.0),
                };
                let to = [from[0] + dx, from[1] + dy];
                let steps = (FLING_MS / 8.0) as usize;
                out.push(point(*from, 0.0));
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    out.push(point(lerp(*from, to, t), FLING_MS * t));
                }
            }
            GestureShape::Hold { at, duration_ms } => {
                finite(at, "at")?;
                let total = duration(*duration_ms, "durationMs")?;
                out.push(point(*at, 0.0));
                push_hold(&mut out, *at, 0.0, total);
            }
            GestureShape::Tap { .. } => {
                return Err("a tap is several presses: use taps".into());
            }
            GestureShape::Pinch { .. } => {
                return Err("a pinch has two paths: use pinch_paths".into());
            }
            GestureShape::Wheel { .. } => {
                return Err("a wheel has no pointer path: use wheel_steps".into());
            }
        }
        if out.len() > MAX_POINTS {
            return Err(format!(
                "gesture has {} points (max {MAX_POINTS})",
                out.len()
            ));
        }
        Ok(out)
    }

    /// A `Pinch`'s two finger paths, opposite each other on a horizontal line through the
    /// centre, with the same timing; the paths end still so the release carries no fling.
    pub fn pinch_paths(&self) -> Result<[Vec<GesturePoint>; 2], String> {
        let GestureShape::Pinch {
            centre,
            from_span,
            to_span,
            pan,
            duration_ms,
        } = self
        else {
            return Err("not a pinch".into());
        };
        if !centre.iter().chain(pan).all(|v| v.is_finite()) {
            return Err("centre and pan must be finite".into());
        }
        if !(from_span.is_finite() && to_span.is_finite() && *from_span > 0.0 && *to_span > 0.0) {
            return Err("spans must be finite and positive".into());
        }
        if !(duration_ms.is_finite() && (0.0..=60_000.0).contains(duration_ms)) {
            return Err("durationMs must be between 0 and 60000 ms".into());
        }
        let steps = ((duration_ms / FRAME_MS).ceil() as usize).max(1);
        let mut paths = [Vec::new(), Vec::new()];
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let half = (from_span + (to_span - from_span) * t) / 2.0;
            let c = [centre[0] + pan[0] * t, centre[1] + pan[1] * t];
            paths[0].push(point([c[0] - half, c[1]], duration_ms * t));
            paths[1].push(point([c[0] + half, c[1]], duration_ms * t));
        }
        let end = [centre[0] + pan[0], centre[1] + pan[1]];
        let half = to_span / 2.0;
        push_hold(&mut paths[0], [end[0] - half, end[1]], *duration_ms, 48.0);
        push_hold(&mut paths[1], [end[0] + half, end[1]], *duration_ms, 48.0);
        Ok(paths)
    }

    /// A `Pinch`'s overall factor, `to_span / from_span`.
    pub fn pinch_scale(&self) -> Option<f64> {
        match self {
            GestureShape::Pinch {
                from_span, to_span, ..
            } if *from_span > 0.0 => Some(to_span / from_span),
            _ => None,
        }
    }

    /// A `Wheel` as steps of at most one notch (48 points) each, so a mouse sends whole notches
    /// and a trackpad a phased run.
    pub fn wheel_steps(&self) -> Result<Vec<[f64; 2]>, String> {
        let GestureShape::Wheel { at, delta, .. } = self else {
            return Err("not a wheel".into());
        };
        if !at.iter().chain(delta).all(|v| v.is_finite()) {
            return Err("at and delta must be finite".into());
        }
        let largest = delta[0].abs().max(delta[1].abs());
        if largest > 100_000.0 {
            return Err("delta must be at most 100000 points".into());
        }
        let count = ((largest / WHEEL_NOTCH).ceil() as usize).max(1);
        Ok((0..count)
            .map(|_| [delta[0] / count as f64, delta[1] / count as f64])
            .collect())
    }

    /// Fling start as the far side of a region of `size`, so the travel fits.
    pub fn fling_start(direction: FlingDirection, size: [f64; 2]) -> [f64; 2] {
        let [w, h] = size;
        match direction {
            FlingDirection::Up => [w / 2.0, h * 0.8],
            FlingDirection::Down => [w / 2.0, h * 0.2],
            FlingDirection::Left => [w * 0.8, h / 2.0],
            FlingDirection::Right => [w * 0.2, h / 2.0],
        }
    }
}

fn point(p: [f64; 2], at_ms: f64) -> GesturePoint {
    GesturePoint {
        x: p[0],
        y: p[1],
        at_ms,
    }
}

fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// A still pointer still reports moves on a touch screen; repeating the point
/// is what lets a velocity tracker settle to zero before the release.
fn push_hold(out: &mut Vec<GesturePoint>, at: [f64; 2], start: f64, hold: f64) {
    let steps = (hold / FRAME_MS).ceil() as usize;
    for i in 1..=steps {
        out.push(point(at, start + (hold * i as f64 / steps as f64)));
    }
}

/// A gesture target inside its window: the window, the target's top-left in the window's
/// content points, and the content points one point of the target covers (below 1 for a
/// simulated device shown smaller than it is).
#[derive(Debug, Clone, PartialEq)]
pub struct WindowFrame {
    pub window_id: String,
    pub origin: [f64; 2],
    pub scale: [f64; 2],
}

impl WindowFrame {
    /// The window point of the target's point `(x, y)`.
    pub fn window_point(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.origin[0] + x * self.scale[0],
            self.origin[1] + y * self.scale[1],
        )
    }
}

/// Real gesture injection into the host window.
#[doc(hidden)]
#[async_trait]
pub trait NativeGesture: Send + Sync {
    /// The devices this host can imitate; empty where it cannot inject.
    fn gesture_inputs(&self) -> Vec<GestureInput>;

    /// False where page gestures reach GPU pages only (iOS has no public touch
    /// injection into a WebView).
    fn webview_page_gestures(&self) -> bool;

    fn host_capabilities(&self) -> Vec<HostCapability>;

    async fn perform_app_gesture(
        &self,
        request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error>;

    /// The visible part of the target as `[left, top, width, height]` in its
    /// own coordinates, so a gesture can start on screen.
    async fn gesture_viewport(&self, target: GestureTarget) -> Result<[f64; 4], Error>;

    /// Where the target sits in its window, so a point of the target can be sent as window
    /// input.
    async fn gesture_window_frame(&self, target: GestureTarget) -> Result<WindowFrame, Error>;

    /// Which view the system gives a touch at `at` (the target's own points: page CSS pixels,
    /// or window points), asked of the dispatch a real touch goes through; `E_NOT_SUPPORTED`
    /// where the host cannot tell.
    async fn input_receiver(
        &self,
        target: GestureTarget,
        at: [f64; 2],
    ) -> Result<InputReceiver, Error> {
        let _ = (target, at);
        Err(Error::not_supported("input_receiver on this host"))
    }

    /// Where the window feedback layer over `target`'s window sits in it: a layer point times
    /// `scale` plus `origin` is a window point. A layer over the whole window, the default,
    /// shares the window's points.
    async fn feedback_frame(&self, target: GestureTarget) -> Result<WindowFrame, Error> {
        let window_id = match target {
            GestureTarget::Window { window_id } => window_id.unwrap_or_default(),
            GestureTarget::Page { .. } => String::new(),
        };
        Ok(WindowFrame {
            window_id,
            origin: [0.0, 0.0],
            scale: [1.0, 1.0],
        })
    }

    /// Turn the host window to `landscape` (wider than tall) or portrait, as
    /// a desktop user resizes it; returns the new content size in points.
    async fn orient_window(&self, landscape: bool) -> Result<[f64; 2], Error>;

    /// Pressable host chrome, optionally limited to one `scope`.
    async fn chrome_elements(&self, scope: Option<String>) -> Result<Vec<ChromeElement>, Error>;

    /// The pull-to-refresh indicator of a page, or `None` when it has none.
    async fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error>;

    /// A back swipe from the window's `edge`, as the system recognises one.
    async fn perform_edge_back(
        &self,
        window_id: Option<String>,
        edge: FlingDirection,
    ) -> Result<AppGestureResult, Error>;
}

impl Receiver {
    /// The lxapp page a WebView shows, from its webtag; a WebView of no page otherwise.
    pub fn web_view(webtag: &str) -> Self {
        let tag = lingxia_surface::WebTag::from(webtag);
        match tag.page_instance_id() {
            Some(instance) if !tag.key().is_empty() => Receiver::Page {
                page_instance_id: instance.to_owned(),
                app_id: tag.extract_parts().0,
                label: "WebView page".into(),
            },
            _ => Receiver::Other {
                label: "a WebView of no page".into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_middle_drag_never_turns_into_a_touch_or_trackpad_scroll() {
        let mut request: AppGestureRequest = serde_json::from_value(serde_json::json!({
            "target":{"kind":"window"}, "button":"middle",
            "shape":{"kind":"line","from":[1,2],"to":[9,8],"duration_ms":50}
        }))
        .unwrap();
        let error = request.require_mouse(&[GestureInput::Touch]).unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::NOT_SUPPORTED);
        request
            .require_mouse(&[GestureInput::Trackpad, GestureInput::Mouse])
            .unwrap();
        assert_eq!(request.input, Some(GestureInput::Mouse));
        request.input = Some(GestureInput::Trackpad);
        let error = request
            .require_mouse(&[GestureInput::Trackpad, GestureInput::Mouse])
            .unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::NOT_SUPPORTED);
    }

    #[test]
    fn a_tap_is_its_count_of_whole_presses_at_one_point() {
        let request = |count| AppGestureRequest {
            target: GestureTarget::Window { window_id: None },
            input: Some(GestureInput::Touch),
            button: Default::default(),
            finger: None,
            shape: GestureShape::Tap {
                at: [10.0, 20.0],
                count,
            },
            end: GestureEnd::Up,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let presses = std::sync::Mutex::new(Vec::new());
        let result = runtime
            .block_on(tap_as_presses(request(2), |press| {
                presses.lock().unwrap().push(press.shape.clone());
                async {
                    Ok(AppGestureResult {
                        input: GestureInput::Touch,
                        delivered: GestureDelivery::View,
                        events: 2,
                        duration_ms: 0.0,
                        finger: None,
                    })
                }
            }))
            .unwrap();
        assert_eq!(result.events, 4, "both presses' events");
        let presses = presses.into_inner().unwrap();
        assert_eq!(presses.len(), 2);
        assert!(presses.iter().all(|shape| matches!(
            shape,
            GestureShape::Hold { at, duration_ms } if *at == [10.0, 20.0] && *duration_ms == 0.0
        )));
        for count in [0, 4] {
            assert!(request(count).shape.taps().unwrap().is_err(), "{count}");
        }
        assert!(
            runtime
                .block_on(tap_as_presses(
                    AppGestureRequest {
                        end: GestureEnd::Hold,
                        ..request(1)
                    },
                    |_| async { unreachable!("no press for a held tap") }
                ))
                .is_err()
        );
    }

    #[test]
    fn a_web_view_is_its_page_by_the_instance_in_its_webtag() {
        let tag = lingxia_surface::WebTag::new("app.example", "pages/home#inst-7", Some(3));
        assert_eq!(
            Receiver::web_view(tag.as_str()),
            Receiver::Page {
                app_id: "app.example".into(),
                page_instance_id: "inst-7".into(),
                label: "WebView page".into(),
            }
        );
        for untagged in [
            "",
            "app.example:browser",
            "app.example:pages/home~child~probe#inst-7#3",
        ] {
            assert!(
                matches!(Receiver::web_view(untagged), Receiver::Other { .. }),
                "{untagged}"
            );
        }
    }

    use super::*;

    #[test]
    fn line_is_spaced_one_frame_apart_and_holds_still() {
        let points = GestureShape::Line {
            from: [10.0, 100.0],
            to: [10.0, 260.0],
            duration_ms: 320.0,
            steps: None,
            hold_ms: 48.0,
        }
        .points()
        .unwrap();
        assert_eq!(points.len(), 1 + 20 + 3);
        assert_eq!(points[0], point([10.0, 100.0], 0.0));
        assert_eq!(points[20], point([10.0, 260.0], 320.0));
        assert!(points.windows(2).all(|w| w[1].at_ms > w[0].at_ms));
        assert!(points[21..].iter().all(|p| p.y == 260.0));
        assert_eq!(points.last().unwrap().at_ms, 368.0);
    }

    #[test]
    fn explicit_steps_win() {
        let points = GestureShape::Line {
            from: [0.0, 0.0],
            to: [100.0, 0.0],
            duration_ms: 100.0,
            steps: Some(4),
            hold_ms: 0.0,
        }
        .points()
        .unwrap();
        let xs: Vec<f64> = points.iter().map(|p| p.x).collect();
        assert_eq!(xs, vec![0.0, 25.0, 50.0, 75.0, 100.0]);
    }

    #[test]
    fn fling_releases_at_the_requested_velocity() {
        let points = GestureShape::Fling {
            from: [200.0, 600.0],
            direction: FlingDirection::Up,
            velocity: 4000.0,
        }
        .points()
        .unwrap();
        let last = points[points.len() - 1];
        let prev = points[points.len() - 2];
        let velocity = (last.y - prev.y) / ((last.at_ms - prev.at_ms) / 1000.0);
        assert!((velocity + 4000.0).abs() < 1e-6, "{velocity}");
        assert_eq!(last.y, 600.0 - 320.0);
    }

    #[test]
    fn invalid_shapes_are_refused() {
        let line = |duration_ms, steps| GestureShape::Line {
            from: [0.0, 0.0],
            to: [f64::NAN, 0.0],
            duration_ms,
            steps,
            hold_ms: 0.0,
        };
        assert!(line(100.0, None).points().is_err());
        let bad_steps = GestureShape::Line {
            from: [0.0, 0.0],
            to: [1.0, 0.0],
            duration_ms: 10.0,
            steps: Some(0),
            hold_ms: 0.0,
        };
        assert!(bad_steps.points().is_err());
        let slow = GestureShape::Fling {
            from: [0.0, 0.0],
            direction: FlingDirection::Down,
            velocity: 0.0,
        };
        assert!(slow.points().is_err());
        let long = GestureShape::Hold {
            at: [0.0, 0.0],
            duration_ms: 120_000.0,
        };
        assert!(long.points().is_err());
    }

    #[test]
    fn requests_round_trip_as_json() {
        let request: AppGestureRequest = serde_json::from_value(serde_json::json!({
            "target": { "kind": "page", "app_id": "a", "webtag": "w" },
            "shape": { "kind": "line", "from": [1, 2], "to": [3, 4], "duration_ms": 100 },
        }))
        .unwrap();
        assert_eq!(request.end, GestureEnd::Up);
        assert!(request.input.is_none());
        assert!(matches!(request.shape, GestureShape::Line { hold_ms, .. } if hold_ms == 0.0));
    }

    #[test]
    fn a_pinch_moves_two_fingers_about_the_centre_to_the_asked_span_and_ends_still() {
        let pinch = GestureShape::Pinch {
            centre: [100.0, 200.0],
            from_span: 40.0,
            to_span: 120.0,
            pan: [10.0, 0.0],
            duration_ms: 160.0,
        };
        assert_eq!(pinch.pinch_scale(), Some(3.0));
        let [a, b] = pinch.pinch_paths().unwrap();
        assert_eq!(a.len(), b.len(), "the fingers move together");
        assert_eq!((a[0].x, b[0].x), (80.0, 120.0));
        let (last_a, last_b) = (a.last().unwrap(), b.last().unwrap());
        assert_eq!(
            (last_a.x, last_b.x),
            (50.0, 170.0),
            "spread 120 about the panned centre"
        );
        let before = &a[a.len() - 2];
        assert_eq!(
            (before.x, before.y),
            (last_a.x, last_a.y),
            "held still before the lift"
        );
        assert!(pinch.points().is_err());
        let flat = GestureShape::Pinch {
            centre: [0.0, 0.0],
            from_span: 0.0,
            to_span: 10.0,
            pan: [0.0, 0.0],
            duration_ms: 100.0,
        };
        assert!(flat.pinch_paths().is_err());
    }

    #[test]
    fn a_wheel_splits_into_steps_of_at_most_one_notch_that_add_up() {
        let wheel = GestureShape::Wheel {
            at: [10.0, 10.0],
            delta: [0.0, -100.0],
            ctrl: false,
            phased: false,
        };
        let steps = wheel.wheel_steps().unwrap();
        assert_eq!(steps.len(), 3);
        assert!(steps.iter().all(|[_, dy]| dy.abs() <= WHEEL_NOTCH));
        assert!((steps.iter().map(|[_, dy]| dy).sum::<f64>() + 100.0).abs() < 1e-9);
        let huge = GestureShape::Wheel {
            at: [0.0, 0.0],
            delta: [1e6, 0.0],
            ctrl: false,
            phased: true,
        };
        assert!(huge.wheel_steps().is_err());
    }
}
