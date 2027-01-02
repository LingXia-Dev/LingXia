use super::app::Platform;
use crate::traits::gesture::PullRefreshIndicator;
use crate::traits::gesture::{AppGestureRequest, AppGestureResult, NativeGesture};
use async_trait::async_trait;
use lingxia_error::Error;

#[async_trait]
impl NativeGesture for Platform {
    #[cfg(target_os = "macos")]
    fn gesture_inputs(&self) -> Vec<crate::traits::gesture::GestureInput> {
        use crate::traits::gesture::GestureInput;
        vec![GestureInput::Mouse, GestureInput::Trackpad]
    }

    #[cfg(target_os = "macos")]
    fn host_capabilities(&self) -> Vec<crate::traits::gesture::HostCapability> {
        use crate::traits::gesture::HostCapability;
        vec![
            HostCapability::Chrome,
            HostCapability::RefreshIndicator,
            HostCapability::HostInput,
        ]
    }

    #[cfg(target_os = "ios")]
    fn gesture_inputs(&self) -> Vec<crate::traits::gesture::GestureInput> {
        vec![crate::traits::gesture::GestureInput::Touch]
    }

    #[cfg(target_os = "ios")]
    fn webview_page_gestures(&self) -> bool {
        false
    }

    // Injected touches reach only the GPU page view; a chrome tap presses the host control
    // under it; a system alert's action or SwiftUI chrome runs what its tap runs.
    #[cfg(target_os = "ios")]
    fn host_capabilities(&self) -> Vec<crate::traits::gesture::HostCapability> {
        vec![
            crate::traits::gesture::HostCapability::Chrome,
            crate::traits::gesture::HostCapability::RefreshIndicator,
        ]
    }

    #[cfg(target_os = "ios")]
    async fn chrome_elements(
        &self,
        scope: Option<String>,
    ) -> Result<Vec<crate::traits::gesture::ChromeElement>, Error> {
        ios::chrome_elements(scope).await
    }

    #[cfg(target_os = "ios")]
    async fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        ios::pull_refresh_indicator(app_id, webtag).await
    }

    async fn perform_app_gesture(
        &self,
        request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error> {
        #[cfg(target_os = "macos")]
        {
            mac::perform(request).await
        }
        #[cfg(not(target_os = "macos"))]
        {
            ios::perform(request).await
        }
    }

    #[cfg(target_os = "macos")]
    async fn gesture_viewport(
        &self,
        target: crate::traits::gesture::GestureTarget,
    ) -> Result<[f64; 4], Error> {
        mac::viewport(target).await
    }

    #[cfg(target_os = "macos")]
    async fn gesture_window_frame(
        &self,
        target: crate::traits::gesture::GestureTarget,
    ) -> Result<crate::traits::gesture::WindowFrame, Error> {
        mac::window_frame(target).await
    }

    #[cfg(target_os = "ios")]
    async fn gesture_viewport(
        &self,
        target: crate::traits::gesture::GestureTarget,
    ) -> Result<[f64; 4], Error> {
        ios::viewport(target).await
    }

    #[cfg(target_os = "macos")]
    async fn input_receiver(
        &self,
        target: crate::traits::gesture::GestureTarget,
        at: [f64; 2],
    ) -> Result<crate::traits::gesture::InputReceiver, Error> {
        mac::input_receiver(target, at).await
    }

    #[cfg(target_os = "macos")]
    async fn feedback_frame(
        &self,
        target: crate::traits::gesture::GestureTarget,
    ) -> Result<crate::traits::gesture::WindowFrame, Error> {
        mac::feedback_frame(target).await
    }

    #[cfg(target_os = "macos")]
    async fn orient_window(&self, landscape: bool) -> Result<[f64; 2], Error> {
        mac::orient_window(landscape).await
    }

    #[cfg(target_os = "macos")]
    async fn chrome_elements(
        &self,
        scope: Option<String>,
    ) -> Result<Vec<crate::traits::gesture::ChromeElement>, Error> {
        mac::chrome_elements(scope).await
    }

    #[cfg(target_os = "macos")]
    async fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        mac::pull_refresh_indicator(app_id, webtag).await
    }

    #[cfg(target_os = "macos")]
    fn webview_page_gestures(&self) -> bool {
        true
    }

    #[cfg(target_os = "macos")]
    async fn perform_edge_back(
        &self,
        _window_id: Option<String>,
        _edge: crate::traits::gesture::FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        Err(Error::not_supported(
            "macOS has no system edge-back gesture".to_string(),
        ))
    }

    #[cfg(target_os = "ios")]
    async fn gesture_window_frame(
        &self,
        _target: crate::traits::gesture::GestureTarget,
    ) -> Result<crate::traits::gesture::WindowFrame, Error> {
        Err(Error::not_supported(
            "iOS does not map page points into a window".to_string(),
        ))
    }

    #[cfg(target_os = "ios")]
    async fn input_receiver(
        &self,
        target: crate::traits::gesture::GestureTarget,
        at: [f64; 2],
    ) -> Result<crate::traits::gesture::InputReceiver, Error> {
        ios::input_receiver(target, at).await
    }

    // A phone turns with the device: rotate it through the device fixture.
    #[cfg(target_os = "ios")]
    async fn orient_window(&self, _landscape: bool) -> Result<[f64; 2], Error> {
        Err(Error::not_supported(
            "window orientation on iOS".to_string(),
        ))
    }

    #[cfg(target_os = "ios")]
    async fn perform_edge_back(
        &self,
        _window_id: Option<String>,
        _edge: crate::traits::gesture::FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        Err(Error::not_supported("edge back on iOS".to_string()))
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::super::mouse::{
        MousePhase, content_point_to_window_point, mouse_event, parse_window_id,
        resolve_page_window, resolve_window,
    };
    use crate::traits::gesture::{
        AppGestureRequest, AppGestureResult, FRAME_MS, GestureDelivery, GestureEnd, GestureInput,
        GesturePoint, GestureShape, GestureTarget, PullRefreshIndicator, TAP_GAP_MS, WHEEL_NOTCH,
    };
    use crate::traits::mouse::AppMouseButton;
    use dispatch2::DispatchQueue;
    use lingxia_error::Error;
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};
    use tokio::sync::oneshot;

    /// A pointer left down by a `Hold` end, continued by a later request.
    #[derive(Clone, Copy)]
    struct Held {
        input: GestureInput,
        button: AppMouseButton,
        window: i64,
        origin: (f64, f64),
        scale: (f64, f64),
        last: (f64, f64),
        cursor: Option<(f64, f64)>,
        window_scroll: bool,
        scrolled: bool,
        began: Instant,
    }

    /// Fingers that rest and lift without ever scrolling press the trackpad: a click.
    fn lifts_as_press(input: GestureInput, end: GestureEnd, scrolled: bool) -> bool {
        input == GestureInput::Trackpad && end == GestureEnd::Up && !scrolled
    }

    #[cfg(test)]
    mod tests {
        use super::{GestureEnd, GestureInput, lifts_as_press, own_points};

        #[test]
        fn only_a_still_trackpad_lift_presses() {
            use GestureEnd::*;
            use GestureInput::*;
            assert!(lifts_as_press(Trackpad, Up, false));
            // A pull or swipe that scrolled ends its scroll; a cancel and a held finger send no click.
            assert!(!lifts_as_press(Trackpad, Up, true));
            assert!(!lifts_as_press(Trackpad, Cancel, false));
            assert!(!lifts_as_press(Trackpad, Hold, false));
            // A mouse already pressed at its first point.
            assert!(!lifts_as_press(Mouse, Up, false));
        }

        #[test]
        fn a_page_shown_smaller_keeps_its_own_points() {
            let scaled_bounds = own_points((400.0, 800.0), (300.0, 600.0), 1.0);
            let zoomed = own_points((300.0, 600.0), (300.0, 600.0), 0.75);
            assert_eq!(scaled_bounds, ((400.0, 800.0), (0.75, 0.75)));
            assert_eq!(zoomed, scaled_bounds);
        }
    }

    type Point = (f64, f64);

    static HELD: Mutex<Option<HashMap<u64, Held>>> = Mutex::new(None);
    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn held() -> std::sync::MutexGuard<'static, Option<HashMap<u64, Held>>> {
        HELD.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Past the core's timed end of a wheel or notch gesture (150 ms), so a spec reads the
    /// page after it heard `end`.
    async fn settle() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    async fn on_main<T: Send + 'static>(
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, Error> {
        let (tx, rx) = oneshot::channel();
        DispatchQueue::main().exec_async(move || {
            let _ = tx.send(work());
        });
        match tokio::time::timeout(Duration::from_secs(2), rx).await {
            Ok(Ok(result)) => result.map_err(Error::internal),
            Ok(Err(_)) => Err(Error::internal("gesture event was dropped")),
            Err(_) => Err(Error::internal("main thread did not answer")),
        }
    }

    fn content_view_of(window: i64) -> Result<(*mut AnyObject, *mut AnyObject), String> {
        unsafe {
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            let window = resolve_window(app, Some(window))
                .ok_or_else(|| format!("no NSWindow with windowNumber={window}"))?;
            let content: *mut AnyObject = msg_send![window, contentView];
            if content.is_null() {
                return Err("NSWindow has no contentView".into());
            }
            Ok((window, content))
        }
    }

    pub(super) async fn viewport(target: GestureTarget) -> Result<[f64; 4], Error> {
        on_main(move || {
            let (_, _, size, _) = resolve(&target)?;
            Ok([0.0, 0.0, size.0, size.1])
        })
        .await
    }

    pub(super) async fn window_frame(
        target: GestureTarget,
    ) -> Result<crate::traits::gesture::WindowFrame, Error> {
        on_main(move || {
            let (window, origin, _, scale) = resolve(&target)?;
            Ok(crate::traits::gesture::WindowFrame {
                window_id: window.to_string(),
                origin: [origin.0, origin.1],
                scale: [scale.0, scale.1],
            })
        })
        .await
    }

    fn resolve_target(target: &GestureTarget) -> Result<(i64, Point, Point), String> {
        resolve(target).map(|(window, origin, _, scale)| (window, origin, scale))
    }

    /// A page's size in its own points and the content points each covers, from its view's
    /// `bounds`, the size `shown` in the content view and the page's `zoom`.
    fn own_points(bounds: Point, shown: Point, zoom: f64) -> (Point, Point) {
        // AppKit derives a scaled view's bounds from its frame: a simulated
        // 414 pt viewport reads 413.99999999999994.
        let whole = |points: f64| (points * 1024.0).round() / 1024.0;
        let size = (whole(bounds.0 / zoom), whole(bounds.1 / zoom));
        let scale = if bounds.0 > 0.0 && bounds.1 > 0.0 {
            (shown.0 / bounds.0 * zoom, shown.1 / bounds.1 * zoom)
        } else {
            (zoom, zoom)
        };
        (size, scale)
    }

    /// Window number, the target's (top-left) origin in the content view, its size in its own
    /// points and the content points each of those covers: a simulated device's page is
    /// shown smaller than the viewport it lays out in.
    fn resolve(target: &GestureTarget) -> Result<(i64, Point, Point, Point), String> {
        use objc2_foundation::NSRect;
        unsafe {
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            let (window, view) = match target {
                GestureTarget::Window { window_id } => {
                    let number =
                        parse_window_id(window_id.as_deref()).map_err(|e| e.to_string())?;
                    let mut window = resolve_window(app, number)
                        .ok_or_else(|| "no NSWindow available for gesture input".to_string())?;
                    // An overlay a dialog made key is not the app's window: its parent is.
                    if number.is_none() {
                        window = host_window(window);
                    }
                    (window, None)
                }
                GestureTarget::Page {
                    app_id,
                    webtag,
                    view,
                } => {
                    let view = match view {
                        Some(ptr) if *ptr != 0 => *ptr as *mut AnyObject,
                        _ => shown_gpu_page(app, app_id, webtag)?,
                    };
                    let window: *mut AnyObject = msg_send![view, window];
                    if window.is_null() {
                        return Err("the page is not in a window".into());
                    }
                    let hidden: bool = msg_send![view, isHiddenOrHasHiddenAncestor];
                    if hidden {
                        return Err("the page is hidden".into());
                    }
                    (window, Some(view))
                }
            };
            let number: isize = msg_send![window, windowNumber];
            let content: *mut AnyObject = msg_send![window, contentView];
            if content.is_null() {
                return Err("NSWindow has no contentView".into());
            }
            let content_size = {
                let bounds: NSRect = msg_send![content, bounds];
                (bounds.size.width, bounds.size.height)
            };
            let (origin, size, scale) = match view {
                None => ((0.0, 0.0), content_size, (1.0, 1.0)),
                Some(view) => {
                    let bounds: NSRect = msg_send![view, bounds];
                    let rect: NSRect = msg_send![view, convertRect: bounds, toView: content];
                    let flipped: bool = msg_send![content, isFlipped];
                    let content_bounds: NSRect = msg_send![content, bounds];
                    let top = if flipped {
                        rect.origin.y
                    } else {
                        content_bounds.size.height - (rect.origin.y + rect.size.height)
                    };
                    // A device skin shrinks a WebView page by its zoom, not by its bounds.
                    let zoom: f64 = if is_web_view(view) {
                        msg_send![view, pageZoom]
                    } else {
                        1.0
                    };
                    let (size, scale) = own_points(
                        (bounds.size.width, bounds.size.height),
                        (rect.size.width, rect.size.height),
                        zoom,
                    );
                    ((rect.origin.x, top), size, scale)
                }
            };
            Ok((number as i64, origin, size, scale))
        }
    }

    /// The shown GPU view of the page `webtag`, in whichever window holds it: a float's page has
    /// a child window of its own, over the page that opened it.
    unsafe fn shown_gpu_page(
        app: *mut AnyObject,
        app_id: &str,
        webtag: &str,
    ) -> Result<*mut AnyObject, String> {
        unsafe fn walk(
            view: *mut AnyObject,
            app_id: &objc2_foundation::NSString,
            webtag: &objc2_foundation::NSString,
        ) -> Option<*mut AnyObject> {
            unsafe {
                if objc_class(view).ends_with("GpuPageView")
                    && msg_send![view, automationShows: app_id, webtag: webtag]
                {
                    return Some(view);
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                (0..count).find_map(|index| {
                    walk(msg_send![subviews, objectAtIndex: index], app_id, webtag)
                })
            }
        }
        let app_id = objc2_foundation::NSString::from_str(app_id);
        let webtag_ns = objc2_foundation::NSString::from_str(webtag);
        unsafe {
            let windows: *mut AnyObject = msg_send![app, windows];
            let count: usize = msg_send![windows, count];
            (0..count)
                .find_map(|index| {
                    let window: *mut AnyObject = msg_send![windows, objectAtIndex: index];
                    let content: *mut AnyObject = msg_send![window, contentView];
                    if content.is_null() {
                        return None;
                    }
                    walk(content, &app_id, &webtag_ns)
                })
                .ok_or_else(|| format!("the GPU page {webtag} is not on screen"))
        }
    }

    trait FromRaw {
        unsafe fn from_raw(raw: *const AnyObject) -> String;
    }
    impl FromRaw for objc2_foundation::NSString {
        unsafe fn from_raw(raw: *const AnyObject) -> String {
            if raw.is_null() {
                return String::new();
            }
            unsafe { (*(raw as *const objc2_foundation::NSString)).to_string() }
        }
    }

    fn uptime() -> f64 {
        objc2_foundation::NSProcessInfo::processInfo().systemUptime()
    }

    fn post_mouse(window: i64, x: f64, y: f64, phase: MousePhase) -> Result<(), String> {
        use objc2_app_kit::NSEvent;
        let (window, content) = content_view_of(window)?;
        let location = content_point_to_window_point(content, x, y)?;
        // A child window that takes the mouse there (an overlay that blocks) gets the press.
        let (window, location) = unsafe { receiving_window(window, location) };
        unsafe {
            let number: isize = msg_send![window, windowNumber];
            let event = mouse_event(number, location, uptime(), phase)?;
            // Queued, not sent: a control's tracking loop started by the down
            // pulls the later events from the queue.
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            let ptr = event.as_ref() as *const NSEvent as *mut AnyObject;
            let _: () = msg_send![app, postEvent: ptr, atStart: false];
        }
        Ok(())
    }

    /// The front-most child window of `window` that takes the mouse at window point `location`,
    /// with the point in it; else `window` and `location`.
    unsafe fn receiving_window(
        window: *mut AnyObject,
        location: objc2_foundation::NSPoint,
    ) -> (*mut AnyObject, objc2_foundation::NSPoint) {
        use objc2_foundation::{NSPoint, NSRect};
        unsafe {
            let screen: NSPoint = msg_send![window, convertPointToScreen: location];
            for child in child_windows_front_first(window) {
                let ignores: bool = msg_send![child, ignoresMouseEvents];
                let frame: NSRect = msg_send![child, frame];
                let inside = screen.x >= frame.origin.x
                    && screen.y >= frame.origin.y
                    && screen.x < frame.origin.x + frame.size.width
                    && screen.y < frame.origin.y + frame.size.height;
                if !ignores && inside {
                    let local: NSPoint = msg_send![child, convertPointFromScreen: screen];
                    return (child, local);
                }
            }
            (window, location)
        }
    }

    /// The window that holds the child window `window`, a float or an overlay; `window` itself
    /// when it is no child.
    unsafe fn host_window(mut window: *mut AnyObject) -> *mut AnyObject {
        loop {
            let parent: *mut AnyObject = unsafe { msg_send![window, parentWindow] };
            if parent.is_null() {
                return window;
            }
            window = parent;
        }
    }

    /// `window`'s point under the screen point `screen`: in AppKit window coordinates, and in
    /// its content view from the top left.
    unsafe fn point_from_screen(
        window: *mut AnyObject,
        screen: objc2_foundation::NSPoint,
    ) -> Result<(objc2_foundation::NSPoint, Point), String> {
        use objc2_foundation::{NSPoint, NSRect};
        unsafe {
            let content: *mut AnyObject = msg_send![window, contentView];
            if content.is_null() {
                return Err("NSWindow has no contentView".into());
            }
            let location: NSPoint = msg_send![window, convertPointFromScreen: screen];
            let point: NSPoint =
                msg_send![content, convertPoint: location, fromView: std::ptr::null::<AnyObject>()];
            let flipped: bool = msg_send![content, isFlipped];
            let bounds: NSRect = msg_send![content, bounds];
            let top = if flipped {
                point.y
            } else {
                bounds.size.height - point.y
            };
            Ok((location, (point.x, top)))
        }
    }

    fn is_web_view(view: *mut AnyObject) -> bool {
        match objc2::runtime::AnyClass::get(c"WKWebView") {
            Some(class) => unsafe { msg_send![view, isKindOfClass: class] },
            None => false,
        }
    }

    /// The lxapp page a WebView shows, from the tag the SDK binds it with.
    unsafe fn web_view_page(view: *mut AnyObject) -> crate::traits::gesture::Receiver {
        use crate::traits::gesture::Receiver;
        let selector = objc2::sel!(automationWebTag);
        let tagged: bool = unsafe { msg_send![view, respondsToSelector: selector] };
        let tag = if tagged {
            objc_text(unsafe { msg_send![view, automationWebTag] })
        } else {
            String::new()
        };
        Receiver::web_view(&tag)
    }

    /// `window`'s visible child windows, front first.
    unsafe fn child_windows_front_first(window: *mut AnyObject) -> Vec<*mut AnyObject> {
        unsafe {
            let children: *mut AnyObject = msg_send![window, childWindows];
            if children.is_null() {
                return Vec::new();
            }
            // Front to back, as the screen shows them. `childWindows` keeps the order they were
            // added in, and `orderedIndex` leaves panels out, which floats are.
            let numbers: *mut AnyObject =
                msg_send![objc2::class!(NSWindow), windowNumbersWithOptions: 0usize];
            let listed: usize = if numbers.is_null() {
                0
            } else {
                msg_send![numbers, count]
            };
            let order: Vec<isize> = (0..listed)
                .map(|index| {
                    let number: *mut AnyObject = msg_send![numbers, objectAtIndex: index];
                    msg_send![number, integerValue]
                })
                .collect();
            let count: usize = msg_send![children, count];
            let mut visible: Vec<(usize, *mut AnyObject)> = (0..count)
                .filter_map(|index| {
                    let child: *mut AnyObject = msg_send![children, objectAtIndex: index];
                    let shown: bool = msg_send![child, isVisible];
                    let number: isize = msg_send![child, windowNumber];
                    let place = order.iter().position(|listed| *listed == number);
                    shown.then_some((place.unwrap_or(usize::MAX), child))
                })
                .collect();
            visible.sort_by_key(|(place, _)| *place);
            visible.into_iter().map(|(_, child)| child).collect()
        }
    }

    fn objc_text(value: *const AnyObject) -> String {
        if value.is_null() {
            return String::new();
        }
        unsafe { (*(value as *const objc2_foundation::NSString)).to_string() }
    }

    fn objc_class(object: *mut AnyObject) -> String {
        unsafe { (*object).class() }
            .name()
            .to_string_lossy()
            .into_owned()
    }

    /// Who takes a press at `window`'s point `location` (AppKit window coordinates), as a
    /// real one is dispatched: a sheet or modal window first, then a child window that takes
    /// the mouse, then the hit view; and the point in the receiver's own points.
    unsafe fn receiver_at(
        window: *mut AnyObject,
        location: objc2_foundation::NSPoint,
    ) -> (crate::traits::gesture::Receiver, Option<[f64; 2]>) {
        use crate::traits::gesture::Receiver;
        use objc2_foundation::{NSPoint, NSRect};
        unsafe {
            let sheet: *mut AnyObject = msg_send![window, attachedSheet];
            if !sheet.is_null() {
                return (
                    Receiver::System {
                        label: objc_class(sheet),
                    },
                    None,
                );
            }
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            let modal: *mut AnyObject = msg_send![app, modalWindow];
            if !modal.is_null() && modal != window {
                return (
                    Receiver::System {
                        label: objc_class(modal),
                    },
                    None,
                );
            }
            let (receiving, location) = receiving_window(window, location);
            let content: *mut AnyObject = msg_send![receiving, contentView];
            let hit: *mut AnyObject = if content.is_null() {
                std::ptr::null_mut()
            } else {
                // `hitTest:` takes a point in the superview's coordinates.
                let superview: *mut AnyObject = msg_send![content, superview];
                let point: NSPoint = if superview.is_null() {
                    location
                } else {
                    msg_send![superview, convertPoint: location, fromView: std::ptr::null::<AnyObject>()]
                };
                msg_send![content, hitTest: point]
            };
            let overlay = receiving != window;
            if hit.is_null() {
                let label = if overlay {
                    objc_class(receiving)
                } else {
                    "nothing takes the press".into()
                };
                return (Receiver::Other { label }, None);
            }
            let mut view = hit;
            while !view.is_null() {
                let name = objc_class(view);
                if name.ends_with("GpuPageView") {
                    let local: NSPoint = msg_send![
                        view,
                        convertPoint: location,
                        fromView: std::ptr::null::<AnyObject>()
                    ];
                    let flipped: bool = msg_send![view, isFlipped];
                    let bounds: NSRect = msg_send![view, bounds];
                    let y = if flipped {
                        local.y
                    } else {
                        bounds.size.height - local.y
                    };
                    let local = Some([local.x, y]);
                    let app_id = objc_text(msg_send![view, automationAppId]);
                    // A float's page is in a child window too: only the feedback layer's has its class.
                    if objc_class(receiving).ends_with("GpuOverlayWindow") {
                        return (
                            Receiver::Feedback {
                                app_id: (!app_id.is_empty()).then_some(app_id),
                                label: "feedback layer".into(),
                            },
                            local,
                        );
                    }
                    let page_instance_id = objc_text(msg_send![view, automationPageInstanceId]);
                    if page_instance_id.is_empty() {
                        return (
                            Receiver::Other {
                                label: "a GPU view of no page".into(),
                            },
                            None,
                        );
                    }
                    return (
                        Receiver::Page {
                            app_id,
                            page_instance_id,
                            label: "GPU page".into(),
                        },
                        local,
                    );
                }
                if is_web_view(view) {
                    // A WebView page has no frame to place the point in: its page alone is
                    // the answer.
                    return (web_view_page(view), None);
                }
                view = msg_send![view, superview];
            }
            if overlay {
                return (
                    Receiver::Other {
                        label: objc_class(receiving),
                    },
                    None,
                );
            }
            // The rest of the window is the host's: title bar, sidebar, tab strip, toolbar.
            (
                Receiver::Chrome {
                    label: objc_class(hit),
                },
                None,
            )
        }
    }

    pub(super) async fn input_receiver(
        target: GestureTarget,
        at: [f64; 2],
    ) -> Result<crate::traits::gesture::InputReceiver, Error> {
        on_main(move || {
            let (number, origin, _, scale) = resolve(&target)?;
            let mut point = (origin.0 + at[0] * scale.0, origin.1 + at[1] * scale.1);
            let (mut window, content) = content_view_of(number)?;
            let mut location = content_point_to_window_point(content, point.0, point.1)?;
            // A float's page: another float may lie over it, and the answer is a point of the
            // app's window.
            if let GestureTarget::Page { .. } = target {
                unsafe {
                    let screen: objc2_foundation::NSPoint =
                        msg_send![window, convertPointToScreen: location];
                    window = host_window(window);
                    (location, point) = point_from_screen(window, screen)?;
                }
            }
            let (receiver, local_point) = unsafe { receiver_at(window, location) };
            Ok(crate::traits::gesture::InputReceiver {
                window_point: [point.0, point.1],
                receiver,
                local_point,
            })
        })
        .await
    }

    /// Where the front-most visible overlay child window of `target`'s window (the feedback
    /// layer, or a media preview over it) sits in the content view, top-left, in points.
    pub(super) async fn feedback_frame(
        target: GestureTarget,
    ) -> Result<crate::traits::gesture::WindowFrame, Error> {
        use objc2_foundation::{NSPoint, NSRect};
        on_main(move || unsafe {
            let (number, _, _, _) = resolve(&target)?;
            let (window, _) = content_view_of(number)?;
            let layer = child_windows_front_first(window)
                .into_iter()
                .find(|child| objc_class(*child).ends_with("GpuOverlayWindow"));
            let layer =
                layer.ok_or_else(|| "no feedback layer shows over this window".to_string())?;
            let frame: NSRect = msg_send![layer, frame];
            let top_left = NSPoint {
                x: frame.origin.x,
                y: frame.origin.y + frame.size.height,
            };
            let (_, origin) = point_from_screen(window, top_left)?;
            Ok(crate::traits::gesture::WindowFrame {
                window_id: number.to_string(),
                origin: [origin.0, origin.1],
                scale: [1.0, 1.0],
            })
        })
        .await
    }

    #[derive(Clone, Copy)]
    enum Scroll {
        Phase(u32),
        WindowPhase(u32),
        Momentum(u32),
    }

    /// A continuous (trackpad) scroll event; `dx`/`dy` are finger travel.
    fn post_scroll(
        window: i64,
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        phase: Scroll,
    ) -> Result<(), String> {
        post_scroll_with(window, x, y, dx, dy, phase, false)
    }

    /// `post_scroll` with Control held, as a trackpad scroll that zooms.
    fn post_scroll_with(
        window: i64,
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        phase: Scroll,
        ctrl: bool,
    ) -> Result<(), String> {
        use objc2_app_kit::NSEvent;
        use objc2_core_foundation::CGPoint;
        use objc2_core_graphics::{
            CGDisplayBounds, CGEvent, CGEventField, CGEventFlags, CGMainDisplayID,
            CGScrollEventUnit,
        };
        let (window, content) = content_view_of(window)?;
        let point = content_point_to_window_point(content, x, y)?;
        unsafe {
            let height = CGDisplayBounds(CGMainDisplayID()).size.height;
            let event = CGEvent::new_scroll_wheel_event2(
                None,
                CGScrollEventUnit::Pixel,
                2,
                dy.round() as i32,
                dx.round() as i32,
                0,
            )
            .ok_or("failed to create scroll event")?;
            let field = |n: u32| CGEventField(n);
            // Continuous, with point deltas, as a trackpad reports them.
            CGEvent::set_integer_value_field(Some(&event), field(88), 1);
            CGEvent::set_double_value_field(Some(&event), field(96), dy);
            CGEvent::set_double_value_field(Some(&event), field(97), dx);
            let (scroll, momentum) = match phase {
                Scroll::Phase(p) | Scroll::WindowPhase(p) => (p, 0),
                Scroll::Momentum(p) => (0, p),
            };
            CGEvent::set_integer_value_field(Some(&event), field(99), i64::from(scroll));
            CGEvent::set_integer_value_field(Some(&event), field(123), i64::from(momentum));
            if ctrl {
                CGEvent::set_flags(Some(&event), CGEventFlags::MaskControl);
            }
            CGEvent::set_location(
                Some(&event),
                CGPoint {
                    x: point.x,
                    y: height - point.y,
                },
            );
            let ns = NSEvent::eventWithCGEvent(&event).ok_or("failed to convert scroll event")?;
            if matches!(phase, Scroll::WindowPhase(_) | Scroll::Momentum(_)) {
                // A synthesized scroll has no window. Hit-test its anchor as for a pointer wheel.
                let view = super::super::mouse::view_at(content, point).unwrap_or(content);
                let ptr = ns.as_ref() as *const NSEvent as *mut AnyObject;
                let _: () = msg_send![view, scrollWheel: ptr];
            } else {
                super::super::mouse::send_event_to_window(window, ns.as_ref());
            }
        }
        Ok(())
    }

    /// A mouse wheel's notches (`lines_y` positive scrolls toward the top, as AppKit reports
    /// it), optionally with Control held.
    fn post_wheel_notch(
        window: i64,
        x: f64,
        y: f64,
        lines_x: i32,
        lines_y: i32,
        ctrl: bool,
    ) -> Result<(), String> {
        use objc2_app_kit::NSEvent;
        use objc2_core_foundation::CGPoint;
        use objc2_core_graphics::{
            CGDisplayBounds, CGEvent, CGEventFlags, CGMainDisplayID, CGScrollEventUnit,
        };
        let (window, content) = content_view_of(window)?;
        let point = content_point_to_window_point(content, x, y)?;
        unsafe {
            let height = CGDisplayBounds(CGMainDisplayID()).size.height;
            let event = CGEvent::new_scroll_wheel_event2(
                None,
                CGScrollEventUnit::Line,
                2,
                lines_y,
                lines_x,
                0,
            )
            .ok_or("failed to create scroll event")?;
            CGEvent::set_flags(
                Some(&event),
                if ctrl {
                    CGEventFlags::MaskControl
                } else {
                    CGEventFlags::empty()
                },
            );
            CGEvent::set_location(
                Some(&event),
                CGPoint {
                    x: point.x,
                    y: height - point.y,
                },
            );
            let ns = NSEvent::eventWithCGEvent(&event).ok_or("failed to convert scroll event")?;
            super::super::mouse::send_event_to_window(window, ns.as_ref());
        }
        Ok(())
    }

    const BEGAN: u32 = 1;
    const CHANGED: u32 = 2;
    const ENDED: u32 = 4;
    const CANCELLED: u32 = 8;

    /// A tap's presses as one run of clicks, each counting those before it, as a user's
    /// double click does.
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
        if input == GestureInput::Touch {
            return Err(Error::not_supported(
                "macOS has no touch screen; use mouse or trackpad",
            ));
        }
        let target = request.target.clone();
        let (window, origin, scale) = on_main(move || resolve_target(&target)).await?;
        let (x, y) = (origin.0 + at[0] * scale.0, origin.1 + at[1] * scale.1);
        let started = Instant::now();
        let button = request.button;
        for clicks in 1..=count as isize {
            if clicks > 1 {
                tokio::time::sleep(Duration::from_millis(TAP_GAP_MS)).await;
            }
            on_main(move || post_mouse(window, x, y, MousePhase::Down(button, clicks))).await?;
            on_main(move || post_mouse(window, x, y, MousePhase::Up(button, clicks))).await?;
        }
        Ok(AppGestureResult {
            input,
            delivered: GestureDelivery::Window,
            events: count * 2,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        })
    }

    pub(super) async fn perform(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
        match request.shape {
            GestureShape::Pinch { .. } => return pinch(request).await,
            GestureShape::Wheel { .. } => return wheel(request).await,
            GestureShape::Tap { .. } => return tap(request).await,
            GestureShape::Line { .. } | GestureShape::Fling { .. } | GestureShape::Hold { .. } => {}
        }
        let points = request.shape.points().map_err(Error::invalid_arg)?;
        let fling = matches!(request.shape, GestureShape::Fling { .. });
        let continued = match request.finger {
            Some(id) => Some(
                held()
                    .as_mut()
                    .and_then(|fingers| fingers.remove(&id))
                    .ok_or_else(|| Error::invalid_arg(format!("finger {id} is not held")))?,
            ),
            None => None,
        };
        let button = continued.map_or(request.button, |held| held.button);
        let input = continued
            .map(|held| held.input)
            .or(request.input)
            .unwrap_or(GestureInput::Trackpad);
        if input == GestureInput::Touch {
            return Err(Error::not_supported(
                "macOS has no touch screen; use mouse or trackpad",
            ));
        }
        if input == GestureInput::Mouse && request.end == GestureEnd::Cancel {
            return Err(Error::invalid_arg(
                "a mouse gesture cannot be cancelled; end it with up",
            ));
        }
        let window_scroll = continued.map_or(
            input == GestureInput::Trackpad
                && matches!(request.target, GestureTarget::Window { .. }),
            |held| held.window_scroll,
        );
        let scroll_phase = move |phase| {
            if window_scroll {
                Scroll::WindowPhase(phase)
            } else {
                Scroll::Phase(phase)
            }
        };
        let (window, origin, scale) = match continued {
            Some(held) => (held.window, held.origin, held.scale),
            None => {
                let target = request.target.clone();
                let anchor = points.first().map(|p| (p.x, p.y));
                on_main(move || {
                    let resolved = resolve_target(&target)?;
                    let Some((x, y)) = anchor.filter(|_| window_scroll) else {
                        return Ok(resolved);
                    };
                    let (host, content) = content_view_of(resolved.0)?;
                    let point = content_point_to_window_point(content, x, y)?;
                    // A popup covering the first point owns the whole swipe, including momentum.
                    unsafe {
                        let (child, _) = receiving_window(host, point);
                        if child == host {
                            return Ok(resolved);
                        }
                        let screen = msg_send![host, convertPointToScreen: point];
                        let (_, local) = point_from_screen(child, screen)?;
                        let number: isize = msg_send![child, windowNumber];
                        Ok((number as i64, (local.0 - x, local.1 - y), resolved.2))
                    }
                })
                .await?
            }
        };
        let started = Instant::now();
        let mut events = 0u32;
        let mut last = continued.map(|held| held.last);
        // Fingers on a trackpad scroll without moving the cursor, so the whole gesture
        // reaches the view under its first point.
        let mut cursor = continued.and_then(|held| held.cursor);
        let began = continued.map_or(started, |held| held.began);
        // A scroll event carries whole points: post the path's rounded travel so a slow drag
        // moves as far as a quick one instead of truncating every step to nothing.
        let whole = |(x, y): (f64, f64), (cx, cy): (f64, f64)| ((x - cx).round(), (y - cy).round());
        let mut posted = continued
            .and_then(|held| held.cursor.map(|cursor| whole(held.last, cursor)))
            .unwrap_or((0.0, 0.0));
        for GesturePoint { x, y, at_ms } in points {
            let due = started + Duration::from_secs_f64(at_ms / 1000.0);
            tokio::time::sleep_until(due.into()).await;
            let (x, y) = (origin.0 + x * scale.0, origin.1 + y * scale.1);
            let previous = last.replace((x, y));
            let (cx, cy) = *cursor.get_or_insert((x, y));
            let travel = whole((x, y), (cx, cy));
            let (dx, dy) = (travel.0 - posted.0, travel.1 - posted.1);
            posted = travel;
            let sent = on_main(move || match (input, previous) {
                (GestureInput::Mouse, None) => {
                    post_mouse(window, x, y, MousePhase::Down(button, 1)).map(|_| true)
                }
                (GestureInput::Mouse, Some(_)) => {
                    post_mouse(window, x, y, MousePhase::Drag(button)).map(|_| true)
                }
                // A trackpad sends nothing for fingers that rest or have not moved.
                (_, None) => Ok(false),
                _ if (dx, dy) == (0.0, 0.0) => Ok(false),
                _ => {
                    let phase = if continued.is_none() && events == 0 {
                        BEGAN
                    } else {
                        CHANGED
                    };
                    post_scroll(window, cx, cy, dx, dy, scroll_phase(phase)).map(|_| true)
                }
            })
            .await?;
            if sent {
                events += 1;
            }
        }
        let (x, y) = last.unwrap_or(origin);
        let finger = match request.end {
            GestureEnd::Hold => {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                held().get_or_insert_with(HashMap::new).insert(
                    id,
                    Held {
                        input,
                        button,
                        window,
                        origin,
                        scale,
                        last: (x, y),
                        cursor,
                        window_scroll,
                        scrolled: continued.is_some_and(|held| held.scrolled) || events > 0,
                        began,
                    },
                );
                Some(id)
            }
            end if lifts_as_press(
                input,
                end,
                continued.is_some_and(|held| held.scrolled) || events > 0,
            ) =>
            {
                // Pressed for as long as the fingers rested, so a hold still reads as one.
                on_main(move || post_mouse(window, x, y, MousePhase::Down(button, 1))).await?;
                tokio::time::sleep(began.elapsed()).await;
                on_main(move || post_mouse(window, x, y, MousePhase::Up(button, 1))).await?;
                events += 2;
                None
            }
            end => {
                let velocity = fling_velocity(&request.shape);
                let (cx, cy) = cursor.unwrap_or((x, y));
                on_main(move || match input {
                    GestureInput::Mouse => post_mouse(window, x, y, MousePhase::Up(button, 1)),
                    _ => {
                        let phase = if end == GestureEnd::Cancel {
                            CANCELLED
                        } else {
                            ENDED
                        };
                        post_scroll(window, cx, cy, 0.0, 0.0, scroll_phase(phase))
                    }
                })
                .await?;
                events += 1;
                if fling && input == GestureInput::Trackpad && end == GestureEnd::Up {
                    events += momentum(window, (cx, cy), velocity).await?;
                }
                None
            }
        };
        Ok(AppGestureResult {
            input,
            delivered: GestureDelivery::Window,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger,
        })
    }

    /// The GPU page view a trackpad pinch goes to: AppKit has no public synthetic magnify.
    fn pinch_view(target: &GestureTarget) -> Result<*mut AnyObject, String> {
        unsafe {
            let view = match target {
                GestureTarget::Page {
                    view: Some(ptr), ..
                } if *ptr != 0 => *ptr as *mut AnyObject,
                GestureTarget::Page { app_id, webtag, .. } => {
                    let app: *mut AnyObject =
                        msg_send![objc2::class!(NSApplication), sharedApplication];
                    shown_gpu_page(app, app_id, webtag)?
                }
                GestureTarget::Window { .. } => {
                    return Err(
                        "a trackpad pinch targets a GPU page; use input mouse for a window".into(),
                    );
                }
            };
            let class: *const AnyObject = msg_send![view, className];
            if !objc2_foundation::NSString::from_raw(class).ends_with("GpuPageView") {
                return Err("a trackpad pinch reaches GPU pages only; use input mouse".into());
            }
            Ok(view)
        }
    }

    /// One magnify phase (1 began, 2 changed, 3 ended) at a page point; false when the page
    /// takes no input now.
    fn magnify(
        target: &GestureTarget,
        scale: f64,
        phase: isize,
        (x, y): Point,
    ) -> Result<bool, String> {
        let view = pinch_view(target)?;
        Ok(unsafe { msg_send![view, automationMagnify: scale, phase: phase, x: x, y: y] })
    }

    /// Ctrl + wheel notches for a zoom by `scale`: 1.2 per notch, zooming in toward the top.
    fn zoom_notches(scale: f64) -> i32 {
        let notches = (scale.ln() / 1.2f64.ln()).round() as i32;
        if notches == 0 && scale != 1.0 {
            if scale > 1.0 { 1 } else { -1 }
        } else {
            notches
        }
    }

    async fn pinch(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
        if request.finger.is_some() || request.end == GestureEnd::Hold {
            return Err(Error::invalid_arg(
                "a pinch is a whole gesture: it neither continues nor holds a finger",
            ));
        }
        let input = request.input.unwrap_or(GestureInput::Trackpad);
        let started = Instant::now();
        let mut events = 0u32;
        match input {
            GestureInput::Touch => {
                return Err(Error::not_supported(
                    "macOS has no touch screen; pinch with trackpad or mouse",
                ));
            }
            GestureInput::Mouse => {
                request.shape.pinch_paths().map_err(Error::invalid_arg)?;
                let GestureShape::Pinch { centre, pan, .. } = request.shape else {
                    return Err(Error::invalid_arg("not a pinch"));
                };
                let scale = request
                    .shape
                    .pinch_scale()
                    .ok_or_else(|| Error::invalid_arg("spans must be finite and positive"))?;
                let notches = zoom_notches(scale);
                let target = request.target.clone();
                let (window, origin, factor) = on_main(move || resolve_target(&target)).await?;
                let at = |t: f64| {
                    (
                        origin.0 + (centre[0] + pan[0] * t) * factor.0,
                        origin.1 + (centre[1] + pan[1] * t) * factor.1,
                    )
                };
                let count = notches.unsigned_abs().max(1);
                for i in 0..count {
                    let (x, y) = at(f64::from(i + 1) / f64::from(count));
                    let lines = notches.signum();
                    on_main(move || post_wheel_notch(window, x, y, 0, lines, true)).await?;
                    events += 1;
                    tokio::time::sleep(Duration::from_secs_f64(FRAME_MS / 1000.0)).await;
                }
            }
            GestureInput::Trackpad => {
                let paths = request.shape.pinch_paths().map_err(Error::invalid_arg)?;
                let mut span: Option<f64> = None;
                let mut centre = (0.0, 0.0);
                for (a, b) in paths[0].iter().zip(&paths[1]) {
                    let due = started + Duration::from_secs_f64(a.at_ms / 1000.0);
                    tokio::time::sleep_until(due.into()).await;
                    let now = (b.x - a.x).hypot(b.y - a.y);
                    let point = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                    let (phase, scale) = match span {
                        None => (1, 1.0),
                        Some(previous) => (2, now / previous),
                    };
                    // The path's still tail adds nothing for a trackpad to report.
                    if phase == 2 && scale == 1.0 && point == centre {
                        continue;
                    }
                    span = Some(now);
                    centre = point;
                    let target = request.target.clone();
                    if !on_main(move || magnify(&target, scale, phase, point)).await? {
                        return Err(Error::internal(
                            "the page is not taking input (behind a dialog or leaving)",
                        ));
                    }
                    events += 1;
                }
                let target = request.target.clone();
                on_main(move || magnify(&target, 1.0, 3, centre)).await?;
                events += 1;
            }
        }
        settle().await;
        Ok(AppGestureResult {
            input,
            delivered: if input == GestureInput::Trackpad {
                GestureDelivery::View
            } else {
                GestureDelivery::Window
            },
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        })
    }

    /// A wheel: notches from a mouse, a phased scroll from a trackpad; real events either way.
    async fn wheel(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
        let GestureShape::Wheel {
            at,
            delta,
            ctrl,
            phased,
        } = request.shape
        else {
            return Err(Error::invalid_arg("not a wheel"));
        };
        if request.finger.is_some() || request.end == GestureEnd::Hold {
            return Err(Error::invalid_arg(
                "a wheel is a whole gesture: it neither continues nor holds a finger",
            ));
        }
        let input = request.input.unwrap_or(if phased {
            GestureInput::Trackpad
        } else {
            GestureInput::Mouse
        });
        if input == GestureInput::Touch {
            return Err(Error::not_supported(
                "a wheel comes from a mouse or a trackpad",
            ));
        }
        let steps = request.shape.wheel_steps().map_err(Error::invalid_arg)?;
        let target = request.target.clone();
        let (window, origin, scale) = on_main(move || resolve_target(&target)).await?;
        let (x, y) = (origin.0 + at[0] * scale.0, origin.1 + at[1] * scale.1);
        let started = Instant::now();
        let mut events = 0u32;
        let frame = Duration::from_secs_f64(FRAME_MS / 1000.0);
        if input == GestureInput::Mouse {
            // Whole notches; AppKit's deltas are positive toward the top.
            let notches = |points: f64| {
                let n = (points / WHEEL_NOTCH).round() as i32;
                if n == 0 && points != 0.0 {
                    points.signum() as i32
                } else {
                    n
                }
            };
            let (nx, ny) = (-notches(delta[0]), -notches(delta[1]));
            for i in 0..nx.unsigned_abs().max(ny.unsigned_abs()) {
                let lx = if i < nx.unsigned_abs() {
                    nx.signum()
                } else {
                    0
                };
                let ly = if i < ny.unsigned_abs() {
                    ny.signum()
                } else {
                    0
                };
                on_main(move || post_wheel_notch(window, x, y, lx, ly, ctrl)).await?;
                events += 1;
                tokio::time::sleep(frame).await;
            }
        } else {
            // Finger travel: content follows the fingers, so a scroll toward the end is negative.
            let mut posted = (0.0, 0.0);
            let mut travel = (0.0, 0.0);
            for (i, [dx, dy]) in steps.into_iter().enumerate() {
                travel = (travel.0 - dx * scale.0, travel.1 - dy * scale.1);
                let step = (travel.0.round() - posted.0, travel.1.round() - posted.1);
                posted = (travel.0.round(), travel.1.round());
                let phase = if i == 0 { BEGAN } else { CHANGED };
                on_main(move || {
                    post_scroll_with(window, x, y, step.0, step.1, Scroll::Phase(phase), ctrl)
                })
                .await?;
                events += 1;
                tokio::time::sleep(frame).await;
            }
            let phase = if request.end == GestureEnd::Cancel {
                CANCELLED
            } else {
                ENDED
            };
            on_main(move || post_scroll_with(window, x, y, 0.0, 0.0, Scroll::Phase(phase), ctrl))
                .await?;
            events += 1;
        }
        settle().await;
        Ok(AppGestureResult {
            input,
            delivered: GestureDelivery::Window,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        })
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

    /// The momentum a trackpad reports after a flick: per-frame deltas
    /// decaying from the release velocity.
    async fn momentum(window: i64, at: (f64, f64), velocity: (f64, f64)) -> Result<u32, Error> {
        const FRAME: f64 = 1.0 / 60.0;
        // AppKit's normal deceleration: velocity keeps 0.998 of itself per millisecond.
        let decay = 0.998f64.powf(FRAME * 1000.0);
        let (mut vx, mut vy) = velocity;
        let mut events = 0;
        let mut phase = 1;
        // Travel not yet posted: events carry whole points.
        let (mut rx, mut ry) = (0.0, 0.0);
        while (vx * FRAME).hypot(vy * FRAME) >= 0.5 && events < 240 {
            rx += vx * FRAME;
            ry += vy * FRAME;
            let (dx, dy) = (rx.trunc(), ry.trunc());
            (rx, ry) = (rx - dx, ry - dy);
            let current = phase;
            on_main(move || post_scroll(window, at.0, at.1, dx, dy, Scroll::Momentum(current)))
                .await?;
            phase = 2;
            events += 1;
            vx *= decay;
            vy *= decay;
            tokio::time::sleep(Duration::from_secs_f64(FRAME)).await;
        }
        on_main(move || post_scroll(window, at.0, at.1, 0.0, 0.0, Scroll::Momentum(3))).await?;
        Ok(events + 1)
    }

    /// The largest visible page view (WebKit or GPU) under `view`.
    unsafe fn largest_page_view(view: *mut AnyObject) -> Option<*mut AnyObject> {
        use objc2_foundation::NSRect;
        unsafe {
            let hidden: bool = msg_send![view, isHiddenOrHasHiddenAncestor];
            if hidden {
                return None;
            }
            let class: *const AnyObject = msg_send![view, className];
            let name = objc2_foundation::NSString::from_raw(class);
            if name.contains("WKWebView") || name.ends_with("GpuPageView") {
                return Some(view);
            }
            let area = |v: *mut AnyObject| {
                let r: NSRect = msg_send![v, bounds];
                r.size.width * r.size.height
            };
            let subviews: *mut AnyObject = msg_send![view, subviews];
            let count: usize = msg_send![subviews, count];
            (0..count)
                .filter_map(|i| largest_page_view(msg_send![subviews, objectAtIndex: i]))
                .max_by(|a, b| area(*a).total_cmp(&area(*b)))
        }
    }

    pub(super) async fn orient_window(landscape: bool) -> Result<[f64; 2], Error> {
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        on_main(move || unsafe {
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            let window = resolve_page_window(app).ok_or("no NSWindow available")?;
            let content: *mut AnyObject = msg_send![window, contentView];
            // The page decides the orientation, not the window: the sidebar and
            // navigation bar make a squarish window's page portrait, and shrinking
            // the window can fold the sidebar into a rail. Re-measure after each turn.
            for _ in 0..3 {
                let bounds: NSRect = msg_send![content, bounds];
                let (w, h) = (bounds.size.width, bounds.size.height);
                let (pw, ph) = largest_page_view(content).map_or((w, h), |page| {
                    let page: NSRect = msg_send![page, bounds];
                    (page.size.width, page.size.height)
                });
                if (pw > ph) == landscape {
                    break;
                }
                let frame: NSRect = msg_send![window, frame];
                let screen: *mut AnyObject = msg_send![window, screen];
                let visible: NSRect = if !screen.is_null() {
                    msg_send![screen, visibleFrame]
                } else {
                    frame
                };
                let chrome_w = w - pw;
                let chrome_h = h - ph;
                let title_h = (frame.size.height - h).max(0.0);
                // macOS caps a window at the screen's visible frame: a page too tall
                // to turn on a small VM display shrinks proportionally until it fits.
                let avail_w = (visible.size.width - chrome_w).max(1.0);
                let avail_h = (visible.size.height - title_h - chrome_h).max(1.0);
                let fit = (avail_w / ph.max(1.0)).min(avail_h / pw.max(1.0)).min(1.0);
                let target_w = (chrome_w + ph * fit).round();
                let target_h = (chrome_h + pw * fit).round();
                let size = NSSize::new(target_w, target_h);
                let _: () = msg_send![window, setContentSize: size];
                let updated: NSRect = msg_send![window, frame];
                let max_x = (visible.origin.x + visible.size.width - updated.size.width)
                    .max(visible.origin.x);
                let max_y = (visible.origin.y + visible.size.height - updated.size.height)
                    .max(visible.origin.y);
                let origin = NSPoint::new(
                    updated.origin.x.clamp(visible.origin.x, max_x),
                    updated.origin.y.clamp(visible.origin.y, max_y),
                );
                let _: () = msg_send![window, setFrameOrigin: origin];
                let _: () = msg_send![content, layoutSubtreeIfNeeded];
            }
            let bounds: NSRect = msg_send![content, bounds];
            Ok([bounds.size.width, bounds.size.height])
        })
        .await
    }

    /// Shell chrome of the key window: controls and sidebar rows, labelled by their
    /// accessibility label, else their title or text, and window text as `text`.
    /// Page views (WebKit, GPU) are not searched, except the host recovery panel over a GPU page.
    pub(super) async fn chrome_elements(
        scope: Option<String>,
    ) -> Result<Vec<crate::traits::gesture::ChromeElement>, Error> {
        use crate::traits::gesture::ChromeElement;
        use objc2_foundation::NSRect;

        unsafe fn class_name(view: *mut AnyObject) -> String {
            unsafe {
                let class: *const AnyObject = msg_send![view, className];
                <objc2_foundation::NSString as FromRaw>::from_raw(class)
            }
        }
        unsafe fn string(value: *const AnyObject) -> String {
            unsafe { <objc2_foundation::NSString as FromRaw>::from_raw(value) }
        }
        unsafe fn texts(view: *mut AnyObject) -> String {
            unsafe {
                let hidden: bool = msg_send![view, isHiddenOrHasHiddenAncestor];
                if hidden {
                    return String::new();
                }
                if class_name(view) == "NSTextField" {
                    let value: *const AnyObject = msg_send![view, stringValue];
                    return string(value);
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                (0..count)
                    .map(|i| texts(msg_send![subviews, objectAtIndex: i]))
                    .filter(|t| !t.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        }
        #[allow(clippy::too_many_arguments)]
        unsafe fn visit(
            view: *mut AnyObject,
            content: *mut AnyObject,
            content_height: f64,
            flipped: bool,
            area: &str,
            scope: &Option<String>,
            out: &mut Vec<ChromeElement>,
        ) {
            unsafe {
                let hidden: bool = msg_send![view, isHiddenOrHasHiddenAncestor];
                let name = class_name(view);
                if hidden || name.contains("WKWebView") {
                    return;
                }
                // A GPU page's own content is not chrome; the host's recovery panel over it is.
                if name.ends_with("GpuPageView") {
                    let subviews: *mut AnyObject = msg_send![view, subviews];
                    let count: usize = msg_send![subviews, count];
                    for i in 0..count {
                        let child: *mut AnyObject = msg_send![subviews, objectAtIndex: i];
                        let id: *const AnyObject = msg_send![child, accessibilityIdentifier];
                        if !id.is_null() && string(id) == "lx-recovery" {
                            visit(
                                child,
                                content,
                                content_height,
                                flipped,
                                "window",
                                scope,
                                out,
                            );
                        }
                    }
                    return;
                }
                let here = if name.contains("Sidebar") {
                    "sidebar"
                } else if name.contains("TabBar") {
                    "tabBar"
                } else if name.contains("Toolbar")
                    || name.contains("NavigationBar")
                    || name.contains("TitleBar")
                {
                    "navigationBar"
                } else {
                    area
                };
                let control: bool = msg_send![view, isKindOfClass: objc2::class!(NSControl)];
                let row = name.ends_with("ItemView");
                if (control || row) && scope.as_deref().is_none_or(|s| s == here) {
                    let ax: *const AnyObject = msg_send![view, accessibilityLabel];
                    let mut label = string(ax);
                    if label.trim().is_empty() {
                        let button: bool = msg_send![view, isKindOfClass: objc2::class!(NSButton)];
                        if button {
                            let title: *const AnyObject = msg_send![view, title];
                            label = string(title);
                        }
                    }
                    if label.trim().is_empty() {
                        label = texts(view);
                    }
                    // Text the host draws outside pages and bars (the recovery panel's message).
                    let text = name == "NSTextField";
                    let editable: bool = text && msg_send![view, isEditable];
                    if !label.trim().is_empty() && (!text || (here == "window" && !editable)) {
                        let bounds: NSRect = msg_send![view, bounds];
                        let rect: NSRect = msg_send![view, convertRect: bounds, toView: content];
                        let top = if flipped {
                            rect.origin.y
                        } else {
                            content_height - (rect.origin.y + rect.size.height)
                        };
                        let selected: bool = msg_send![view, isAccessibilitySelected];
                        let role = if text {
                            "text"
                        } else if row {
                            "tab"
                        } else {
                            "button"
                        };
                        out.push(ChromeElement {
                            label: label.trim().to_owned(),
                            role: role.into(),
                            scope: here.into(),
                            selected,
                            bounds: [rect.origin.x, top, rect.size.width, rect.size.height],
                        });
                        return;
                    }
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                for i in 0..count {
                    let child: *mut AnyObject = msg_send![subviews, objectAtIndex: i];
                    visit(child, content, content_height, flipped, here, scope, out);
                }
                // SwiftUI draws its controls without views; their accessibility elements stand in.
                if name.contains("HostingView") && scope.as_deref().is_none_or(|s| s == here) {
                    ax_visit(swiftui_elements(view), content, flipped, here, out);
                }
            }
        }

        /// A SwiftUI host's accessibility elements. SwiftUI builds them only once an assistive
        /// client turns on `AXEnhancedUserInterface`; turning it on and back builds them at once,
        /// and they stay.
        unsafe fn swiftui_elements(view: *mut AnyObject) -> *mut AnyObject {
            unsafe {
                let children: *mut AnyObject = msg_send![view, accessibilityChildren];
                let count: usize = if children.is_null() {
                    0
                } else {
                    msg_send![children, count]
                };
                if count > 0 {
                    return children;
                }
                let app: *mut AnyObject =
                    msg_send![objc2::class!(NSApplication), sharedApplication];
                let attribute = objc2_foundation::NSString::from_str("AXEnhancedUserInterface");
                let previous: *mut AnyObject =
                    msg_send![app, accessibilityAttributeValue: &*attribute];
                let on = objc2_foundation::NSNumber::new_bool(true);
                let _: () = msg_send![app, accessibilitySetValue: &*on, forAttribute: &*attribute];
                let children: *mut AnyObject = msg_send![view, accessibilityChildren];
                let restore = if previous.is_null() {
                    objc2_foundation::NSNumber::new_bool(false)
                } else {
                    let was: bool = msg_send![previous, boolValue];
                    objc2_foundation::NSNumber::new_bool(was)
                };
                let _: () =
                    msg_send![app, accessibilitySetValue: &*restore, forAttribute: &*attribute];
                children
            }
        }

        /// Buttons among `elements` (an `NSArray` of accessibility elements), by their label and
        /// screen frame converted into `content`.
        unsafe fn ax_visit(
            elements: *mut AnyObject,
            content: *mut AnyObject,
            flipped: bool,
            area: &str,
            out: &mut Vec<ChromeElement>,
        ) {
            unsafe {
                if elements.is_null() {
                    return;
                }
                let count: usize = msg_send![elements, count];
                for i in 0..count {
                    let element: *mut AnyObject = msg_send![elements, objectAtIndex: i];
                    let role: *const AnyObject = msg_send![element, accessibilityRole];
                    let role = string(role);
                    if matches!(role.as_str(), "AXButton" | "AXRadioButton" | "AXTab") {
                        let ax: *const AnyObject = msg_send![element, accessibilityLabel];
                        let label = string(ax);
                        if !label.trim().is_empty() {
                            let screen: NSRect = msg_send![element, accessibilityFrame];
                            let window: *mut AnyObject = msg_send![content, window];
                            let in_window: NSRect =
                                msg_send![window, convertRectFromScreen: screen];
                            let rect: NSRect = msg_send![content, convertRect: in_window, fromView: std::ptr::null_mut::<AnyObject>()];
                            let bounds: NSRect = msg_send![content, bounds];
                            let top = if flipped {
                                rect.origin.y
                            } else {
                                bounds.size.height - (rect.origin.y + rect.size.height)
                            };
                            let selected: bool = msg_send![element, isAccessibilitySelected];
                            out.push(ChromeElement {
                                label: label.trim().to_owned(),
                                role: if area == "tabBar" {
                                    "tab".into()
                                } else {
                                    "button".into()
                                },
                                scope: area.into(),
                                selected,
                                bounds: [rect.origin.x, top, rect.size.width, rect.size.height],
                            });
                            continue;
                        }
                    }
                    let children: *mut AnyObject = msg_send![element, accessibilityChildren];
                    ax_visit(children, content, flipped, area, out);
                }
            }
        }

        /// A collapsed sidebar rail shows its tabs as a pointer at the edge would.
        unsafe fn reveal_tabs(view: *mut AnyObject) -> bool {
            unsafe {
                let reveal = objc2::sel!(lxRevealTabsForAutomation);
                let responds: bool = msg_send![view, respondsToSelector: reveal];
                if responds {
                    let revealed: bool = msg_send![view, lxRevealTabsForAutomation];
                    return revealed;
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                (0..count).any(|i| reveal_tabs(msg_send![subviews, objectAtIndex: i]))
            }
        }

        // Only a query for tabs peeks the rail: the peek covers the page's left edge.
        if matches!(scope.as_deref(), Some("sidebar" | "tabBar")) {
            let revealed = on_main(|| unsafe {
                let app: *mut AnyObject =
                    msg_send![objc2::class!(NSApplication), sharedApplication];
                let window = resolve_page_window(app).ok_or("no NSWindow available")?;
                let content: *mut AnyObject = msg_send![window, contentView];
                Ok::<_, String>(!content.is_null() && reveal_tabs(content))
            })
            .await?;
            if revealed {
                // The rail slides open before its rows can be pressed.
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }

        on_main(move || unsafe {
            let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
            let window = resolve_page_window(app).ok_or("no NSWindow available")?;
            let content: *mut AnyObject = msg_send![window, contentView];
            if content.is_null() {
                return Err("NSWindow has no contentView".to_string());
            }
            let bounds: NSRect = msg_send![content, bounds];
            let flipped: bool = msg_send![content, isFlipped];
            let mut out = Vec::new();
            visit(
                content,
                content,
                bounds.size.height,
                flipped,
                "window",
                &scope,
                &mut out,
            );
            Ok(out)
        })
        .await
    }

    pub(super) async fn pull_refresh_indicator(
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        use std::ffi::{CString, c_char, c_void};
        type StateFn = unsafe extern "C" fn(
            *const c_char,
            *const c_char,
            *mut c_char,
            isize,
            *mut f64,
        ) -> bool;
        unsafe extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        }
        const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
        let app = CString::new(app_id).map_err(|e| Error::invalid_arg(e.to_string()))?;
        let tag = CString::new(webtag).map_err(|e| Error::invalid_arg(e.to_string()))?;
        on_main(move || {
            let symbol = unsafe { dlsym(RTLD_DEFAULT, c"lx_mac_pull_refresh_state".as_ptr()) };
            if symbol.is_null() {
                return Err("this host has no macOS pull-to-refresh".to_string());
            }
            let read: StateFn = unsafe { std::mem::transmute(symbol) };
            let mut phase = [0 as c_char; 16];
            let mut offset = 0.0;
            let found = unsafe {
                read(
                    app.as_ptr(),
                    tag.as_ptr(),
                    phase.as_mut_ptr(),
                    phase.len() as isize,
                    &mut offset,
                )
            };
            if !found {
                return Ok(None);
            }
            let phase = unsafe { std::ffi::CStr::from_ptr(phase.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            Ok(Some(PullRefreshIndicator { phase, offset }))
        })
        .await
    }
}

/// iOS has no public touch injection, so a GPU page takes the points straight
/// into its view's touch path; WebView pages and window gestures stay out of reach.
#[cfg(target_os = "ios")]
mod ios {
    use crate::traits::gesture::{
        AppGestureRequest, AppGestureResult, FRAME_MS, GestureDelivery, GestureEnd, GestureInput,
        GesturePoint, GestureShape, GestureTarget, WHEEL_NOTCH, tap_as_presses,
    };
    use dispatch2::DispatchQueue;
    use lingxia_error::Error;
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_core_foundation::{CGPoint, CGRect};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};
    use tokio::sync::oneshot;

    /// A finger left down by a `Hold` end: the page view it is on and where it rests.
    #[derive(Clone, Copy)]
    struct Held {
        view: usize,
        last: (f64, f64),
    }

    static HELD: Mutex<Option<HashMap<u64, Held>>> = Mutex::new(None);
    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn held() -> std::sync::MutexGuard<'static, Option<HashMap<u64, Held>>> {
        HELD.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Past the core's timed end of a wheel or notch gesture (150 ms), so a spec reads the
    /// page after it heard `end`.
    async fn settle() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    async fn on_main<T: Send + 'static>(
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, Error> {
        let (tx, rx) = oneshot::channel();
        DispatchQueue::main().exec_async(move || {
            let _ = tx.send(work());
        });
        match tokio::time::timeout(Duration::from_secs(2), rx).await {
            Ok(Ok(result)) => result.map_err(Error::internal),
            Ok(Err(_)) => Err(Error::internal("gesture event was dropped")),
            Err(_) => Err(Error::internal("main thread did not answer")),
        }
    }

    /// Swift's runtime name for the page view ends with its type name.
    fn is_gpu_page(view: *mut AnyObject) -> bool {
        !view.is_null()
            && unsafe { (*view).class() }
                .name()
                .to_bytes()
                .ends_with(b"GpuPageView")
    }

    /// Every GPU page view on screen, back to front.
    fn gpu_pages() -> Vec<usize> {
        unsafe fn walk(view: *mut AnyObject, found: &mut Vec<usize>) {
            unsafe {
                let hidden: bool = msg_send![view, isHidden];
                if hidden {
                    return;
                }
                if is_gpu_page(view) {
                    found.push(view as usize);
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                for index in 0..count {
                    let child: *mut AnyObject = msg_send![subviews, objectAtIndex: index];
                    walk(child, found);
                }
            }
        }
        unsafe {
            let app: *mut AnyObject = msg_send![objc2::class!(UIApplication), sharedApplication];
            let windows: *mut AnyObject = msg_send![app, windows];
            let count: usize = msg_send![windows, count];
            let mut found = Vec::new();
            for index in 0..count {
                let window: *mut AnyObject = msg_send![windows, objectAtIndex: index];
                walk(window, &mut found);
            }
            found
        }
    }

    fn page_view(target: &GestureTarget) -> Result<usize, String> {
        match target {
            GestureTarget::Page { view: Some(view), .. }
                if *view != 0 && !is_gpu_page(*view as *mut AnyObject) =>
            {
                Err("iOS takes automated touches on GPU pages only; a WebView page has no public touch injection".into())
            }
            GestureTarget::Page { app_id, webtag, .. } => shown_gpu_page(app_id, webtag),
            GestureTarget::Window { .. } => {
                Err("iOS has no public touch injection into a window; target a GPU page".into())
            }
        }
    }

    /// The on-screen GPU view of the page `webtag`: during a push or pop the page leaving
    /// is still on screen, and may be the front-most.
    fn shown_gpu_page(app_id: &str, webtag: &str) -> Result<usize, String> {
        let app_id = objc2_foundation::NSString::from_str(app_id);
        let webtag_ns = objc2_foundation::NSString::from_str(webtag);
        gpu_pages()
            .into_iter()
            .rev()
            .find(|&view| unsafe {
                msg_send![view as *mut AnyObject, automationShows: &*app_id, webtag: &*webtag_ns]
            })
            .ok_or_else(|| format!("the GPU page {webtag} is not on screen"))
    }

    pub(super) async fn viewport(target: GestureTarget) -> Result<[f64; 4], Error> {
        on_main(move || {
            // Reading a size needs no touch injection: a window target is the key window,
            // in the points chrome bounds and chrome taps use.
            let view = match target {
                GestureTarget::Window { .. } => key_window().ok_or("no key window")?,
                _ => page_view(&target)? as *mut AnyObject,
            };
            let bounds: CGRect = unsafe { msg_send![view, bounds] };
            Ok([0.0, 0.0, bounds.size.width, bounds.size.height])
        })
        .await
    }

    const DOWN: isize = 0;
    const MOVE: isize = 1;
    const UP: isize = 2;
    const CANCEL: isize = 3;

    /// One phase of automated finger `finger` at a view point; false when the page refused it.
    fn touch(view: usize, finger: u64, phase: isize, (x, y): (f64, f64)) -> Result<bool, String> {
        // The page the gesture began on must still be on screen, which also keeps a page
        // released since out of reach.
        if !gpu_pages().contains(&view) {
            return Err("the page left the screen during the gesture".into());
        }
        Ok(unsafe {
            msg_send![view as *mut AnyObject, automationTouch: phase, finger: finger, x: x, y: y]
        })
    }

    pub(super) async fn perform(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
        match request.shape {
            GestureShape::Pinch { .. } => return pinch(request).await,
            GestureShape::Wheel { .. } => return wheel(request).await,
            GestureShape::Tap { .. } => {
                return Box::pin(tap_as_presses(request, perform)).await;
            }
            GestureShape::Line { .. } | GestureShape::Fling { .. } | GestureShape::Hold { .. } => {}
        }
        if let Some(input) = request.input
            && input != GestureInput::Touch
        {
            return Err(Error::not_supported(format!(
                "{input:?} gestures are not available on iOS; use touch"
            )));
        }
        let points = request.shape.points().map_err(Error::invalid_arg)?;
        let continued = match request.finger {
            Some(id) => Some(
                held()
                    .as_mut()
                    .and_then(|fingers| fingers.remove(&id))
                    .ok_or_else(|| Error::invalid_arg(format!("finger {id} is not held")))?,
            ),
            None => None,
        };
        if continued.is_none() && matches!(request.target, GestureTarget::Window { .. }) {
            return press_control(&points, request.end).await;
        }
        let view = match continued {
            Some(finger) => finger.view,
            None => {
                let target = request.target.clone();
                on_main(move || page_view(&target)).await?
            }
        };
        // A finger keeps its id while held, so several held at once stay apart.
        let id = request
            .finger
            .unwrap_or_else(|| NEXT.fetch_add(1, Ordering::Relaxed));
        let started = Instant::now();
        let mut events = 0u32;
        let mut last = continued.map(|finger| finger.last);
        for GesturePoint { x, y, at_ms } in points {
            let due = started + Duration::from_secs_f64(at_ms / 1000.0);
            tokio::time::sleep_until(due.into()).await;
            let phase = if last.is_none() { DOWN } else { MOVE };
            last = Some((x, y));
            if !on_main(move || touch(view, id, phase, (x, y))).await? {
                return Err(Error::internal(
                    "the page is not taking input (behind a dialog or leaving)",
                ));
            }
            events += 1;
        }
        let at = last.ok_or_else(|| Error::invalid_arg("no points"))?;
        let finger = match request.end {
            GestureEnd::Hold => {
                held()
                    .get_or_insert_with(HashMap::new)
                    .insert(id, Held { view, last: at });
                Some(id)
            }
            end => {
                let phase = if end == GestureEnd::Cancel {
                    CANCEL
                } else {
                    UP
                };
                on_main(move || touch(view, id, phase, at)).await?;
                events += 1;
                None
            }
        };
        Ok(AppGestureResult {
            input: GestureInput::Touch,
            delivered: GestureDelivery::View,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger,
        })
    }

    /// Two automated fingers through the page's touch path, with one timing.
    async fn pinch(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
        if let Some(input) = request.input
            && input != GestureInput::Touch
        {
            return Err(Error::not_supported(format!(
                "{input:?} pinches are not available on iOS; use touch"
            )));
        }
        if request.finger.is_some() || request.end == GestureEnd::Hold {
            return Err(Error::invalid_arg(
                "a pinch is a whole gesture: hold fingers with touch() to pinch by hand",
            ));
        }
        let paths = request.shape.pinch_paths().map_err(Error::invalid_arg)?;
        let target = request.target.clone();
        let view = on_main(move || page_view(&target)).await?;
        let ids = [
            NEXT.fetch_add(1, Ordering::Relaxed),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ];
        let started = Instant::now();
        let mut events = 0u32;
        let mut last = None;
        for (a, b) in paths[0].iter().zip(&paths[1]) {
            let due = started + Duration::from_secs_f64(a.at_ms / 1000.0);
            tokio::time::sleep_until(due.into()).await;
            let phase = if last.is_none() { DOWN } else { MOVE };
            let points = [(a.x, a.y), (b.x, b.y)];
            last = Some(points);
            let taken =
                on_main(move || {
                    Ok(touch(view, ids[0], phase, points[0])?
                        && touch(view, ids[1], phase, points[1])?)
                })
                .await?;
            if !taken {
                return Err(Error::internal(
                    "the page is not taking input (behind a dialog or leaving)",
                ));
            }
            events += 2;
        }
        let points = last.ok_or_else(|| Error::invalid_arg("no points"))?;
        let phase = if request.end == GestureEnd::Cancel {
            CANCEL
        } else {
            UP
        };
        on_main(move || {
            touch(view, ids[0], phase, points[0])?;
            touch(view, ids[1], phase, points[1])
        })
        .await?;
        events += 2;
        settle().await;
        Ok(AppGestureResult {
            input: GestureInput::Touch,
            delivered: GestureDelivery::View,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        })
    }

    /// An iPad pointer's wheel, into the page's wheel entry: no public scroll injection.
    async fn wheel(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
        let GestureShape::Wheel {
            at,
            delta,
            ctrl,
            phased,
        } = request.shape
        else {
            return Err(Error::invalid_arg("not a wheel"));
        };
        if request.finger.is_some() || request.end == GestureEnd::Hold {
            return Err(Error::invalid_arg(
                "a wheel is a whole gesture: it neither continues nor holds a finger",
            ));
        }
        let input = request.input.unwrap_or(if phased {
            GestureInput::Trackpad
        } else {
            GestureInput::Mouse
        });
        if input == GestureInput::Touch {
            return Err(Error::not_supported(
                "a wheel comes from an iPad's mouse or trackpad",
            ));
        }
        let steps = request.shape.wheel_steps().map_err(Error::invalid_arg)?;
        let target = request.target.clone();
        let view = on_main(move || page_view(&target)).await?;
        let started = Instant::now();
        let mut events = 0u32;
        let frame = Duration::from_secs_f64(FRAME_MS / 1000.0);
        // The page's wheel entry takes AppKit's sign: positive toward the top.
        let send = move |dx: f64, dy: f64, phase: isize| {
            on_main(move || wheel_event(view, (-dx, -dy), at, phase, ctrl))
        };
        if input == GestureInput::Mouse {
            for [dx, dy] in steps {
                if !send(dx / WHEEL_NOTCH, dy / WHEEL_NOTCH, 0).await? {
                    return Err(Error::internal(
                        "the page is not taking input (behind a dialog or leaving)",
                    ));
                }
                events += 1;
                tokio::time::sleep(frame).await;
            }
        } else {
            for (i, [dx, dy]) in steps.into_iter().enumerate() {
                if !send(dx, dy, if i == 0 { 1 } else { 2 }).await? {
                    return Err(Error::internal(
                        "the page is not taking input (behind a dialog or leaving)",
                    ));
                }
                events += 1;
                tokio::time::sleep(frame).await;
            }
            send(0.0, 0.0, 3).await?;
            events += 1;
        }
        settle().await;
        Ok(AppGestureResult {
            input,
            delivered: GestureDelivery::View,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        })
    }

    /// One wheel event (`delta` in points, or notches for phase 0) at a view point.
    fn wheel_event(
        view: usize,
        (dx, dy): (f64, f64),
        [x, y]: [f64; 2],
        phase: isize,
        ctrl: bool,
    ) -> Result<bool, String> {
        if !gpu_pages().contains(&view) {
            return Err("the page left the screen during the gesture".into());
        }
        Ok(unsafe {
            msg_send![view as *mut AnyObject, automationWheel: dx, dy: dy, x: x, y: y, phase: phase, ctrl: ctrl]
        })
    }

    /// Whether the host's app sheet is still animating; call on the main thread.
    fn sheet_is_moving() -> bool {
        objc2::runtime::AnyClass::get(c"LxHostChrome")
            .is_some_and(|host| unsafe { msg_send![host, sheetIsMoving] })
    }

    /// What a window press found under its point.
    enum Pressed {
        /// The host ran the press itself.
        Done,
        /// A control held down, retained until its [`release`].
        Control(usize),
        Page(usize, (f64, f64)),
    }

    /// Sends `control` its touch-down and keeps it alive until its [`release`]; main thread only.
    unsafe fn press_down(control: *mut AnyObject) -> usize {
        unsafe {
            let held: *mut AnyObject = msg_send![control, retain];
            // UIControlEventTouchDown
            let _: () = msg_send![held, sendActionsForControlEvents: 1usize];
            held as usize
        }
    }

    /// Lifts the finger off a pressed control; one that left the window meanwhile is cancelled,
    /// as UIKit does. Main thread only.
    fn release(control: usize) {
        let control = control as *mut AnyObject;
        unsafe {
            let window: *mut AnyObject = msg_send![control, window];
            // UIControlEventTouchCancel, UIControlEventTouchUpInside
            let event = if window.is_null() {
                1usize << 8
            } else {
                1 << 6
            };
            let _: () = msg_send![control, sendActionsForControlEvents: event];
            let _: () = msg_send![control, release];
        }
    }

    /// A window tap: iOS has no public touch injection into a window, so the host control
    /// under the point gets its touch-down and, after the press's length, its touch-up; GPU content
    /// takes it as a page touch.
    async fn press_control(
        points: &[GesturePoint],
        end: GestureEnd,
    ) -> Result<AppGestureResult, Error> {
        let (Some(first), Some(last)) = (points.first(), points.last()) else {
            return Err(Error::invalid_arg("no points"));
        };
        if end != GestureEnd::Up || (first.x - last.x).abs() > 1.0 || (first.y - last.y).abs() > 1.0
        {
            return Err(Error::not_supported(
                "iOS presses host chrome with a tap only; drags reach GPU pages",
            ));
        }
        let started = Instant::now();
        let (x, y) = (last.x, last.y);
        // A press lands where a sheet comes to rest: wait out its spring's tail, which moves
        // the sheet less than a point a frame long after its controls look still.
        let settle_by = started + Duration::from_secs(2);
        while on_main(|| Ok(sheet_is_moving())).await? && Instant::now() < settle_by {
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
        let pressed = on_main(move || unsafe {
            let window = key_window().ok_or("no key window")?;
            let point = CGPoint { x, y };
            if sheet_is_moving() {
                return Err("an app sheet is still moving".to_string());
            }
            // A system alert's action and SwiftUI chrome take no touches from code: the host
            // runs what their tap runs.
            match front_pressable(window, point) {
                Some(Pressable::Probe(probe)) => {
                    let pressed: bool = msg_send![probe, press];
                    return if pressed {
                        Ok(Pressed::Done)
                    } else {
                        Err("the control under the tap presses nothing".to_string())
                    };
                }
                Some(Pressable::AlertAction(title)) => {
                    let host = objc2::runtime::AnyClass::get(c"LxHostChrome")
                        .ok_or("the host registers no alert presses")?;
                    let title = objc2_foundation::NSString::from_str(&title);
                    let pressed: bool = msg_send![host, pressAlertAction: &*title];
                    return if pressed {
                        Ok(Pressed::Done)
                    } else {
                        Err(format!("no alert action {title} on screen"))
                    };
                }
                Some(Pressable::SheetOutside) => {
                    let host = objc2::runtime::AnyClass::get(c"LxHostChrome")
                        .ok_or("the host registers no sheet presses")?;
                    let pressed: bool = msg_send![host, pressOutsideSheet];
                    return if pressed {
                        Ok(Pressed::Done)
                    } else {
                        Err("no app sheet is settled over the dimmed area".to_string())
                    };
                }
                Some(Pressable::Control(control)) => {
                    let enabled: bool = msg_send![control, isEnabled];
                    if !enabled {
                        return Err("the control under the tap is disabled".to_string());
                    }
                    return Ok(Pressed::Control(press_down(control)));
                }
                None => {}
            }
            // The view a real touch would reach, so the press and `input_receiver` agree.
            let mut view = receiving_view(point).unwrap_or(std::ptr::null_mut());
            let control = objc2::class!(UIControl);
            while !view.is_null() {
                let is_control: bool = msg_send![view, isKindOfClass: control];
                if is_control {
                    let enabled: bool = msg_send![view, isEnabled];
                    if !enabled {
                        return Err("the control under the tap is disabled".to_string());
                    }
                    return Ok(Pressed::Control(press_down(view)));
                }
                if is_gpu_page(view) {
                    // The GPU page the window's hit-test found takes the tap as a finger's, so
                    // a layer that cannot take touches fails here as it does for the user.
                    let local: CGPoint = msg_send![view, convertPoint: point, fromView: window];
                    return Ok(Pressed::Page(view as usize, (local.x, local.y)));
                }
                view = msg_send![view, superview];
            }
            Err(format!("no host control at {x:.0},{y:.0}"))
        })
        .await?;
        let (delivered, events) = match pressed {
            Pressed::Done => (GestureDelivery::Window, 1),
            Pressed::Control(control) => {
                // A press-and-hold control acts on how long the finger stays down.
                tokio::time::sleep(Duration::from_secs_f64((last.at_ms - first.at_ms) / 1000.0))
                    .await;
                on_main(move || {
                    release(control);
                    Ok(())
                })
                .await?;
                (GestureDelivery::Window, 2)
            }
            Pressed::Page(page, at) => {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                for phase in [DOWN, UP] {
                    if !on_main(move || touch(page, id, phase, at)).await? {
                        return Err(Error::internal(
                            "the page is not taking input (behind a dialog or leaving)",
                        ));
                    }
                }
                (GestureDelivery::View, 2)
            }
        };
        Ok(AppGestureResult {
            input: GestureInput::Touch,
            delivered,
            events,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            finger: None,
        })
    }

    /// The view UIKit's own dispatch gives a touch at key-window point `point`: the front-most
    /// window, by level and then order, whose hit test takes it.
    unsafe fn receiving_view(point: CGPoint) -> Option<*mut AnyObject> {
        unsafe {
            let key = key_window()?;
            let mut windows: Vec<(f64, usize, *mut AnyObject)> = app_windows()
                .into_iter()
                .enumerate()
                .map(|(order, window)| {
                    let level: f64 = msg_send![window, windowLevel];
                    (level, order, window)
                })
                .collect();
            windows.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
            windows.into_iter().find_map(|(_, _, window)| {
                let hidden: bool = msg_send![window, isHidden];
                if hidden {
                    return None;
                }
                let local: CGPoint = msg_send![window, convertPoint: point, fromWindow: key];
                let hit: *mut AnyObject =
                    msg_send![window, hitTest: local, withEvent: std::ptr::null_mut::<AnyObject>()];
                (!hit.is_null()).then_some(hit)
            })
        }
    }

    /// Who takes a touch at key-window point `point`, and the point in that view.
    fn is_web_view(view: *mut AnyObject) -> bool {
        match objc2::runtime::AnyClass::get(c"WKWebView") {
            Some(class) => unsafe { msg_send![view, isKindOfClass: class] },
            None => false,
        }
    }

    /// The lxapp page a WebView shows, from the tag the SDK binds it with.
    unsafe fn web_view_page(view: *mut AnyObject) -> crate::traits::gesture::Receiver {
        let selector = objc2::sel!(automationWebTag);
        let tagged: bool = unsafe { msg_send![view, respondsToSelector: selector] };
        let tag = if tagged {
            text(unsafe { msg_send![view, automationWebTag] })
        } else {
            String::new()
        };
        crate::traits::gesture::Receiver::web_view(&tag)
    }

    unsafe fn receiver_at(
        point: CGPoint,
    ) -> Result<(crate::traits::gesture::Receiver, Option<[f64; 2]>), String> {
        use crate::traits::gesture::Receiver;
        unsafe {
            let key = key_window().ok_or("no key window")?;
            let Some(hit) = receiving_view(point) else {
                return Ok((
                    Receiver::Other {
                        label: "nothing takes the touch".into(),
                    },
                    None,
                ));
            };
            let mut view = hit;
            while !view.is_null() {
                if is_gpu_page(view) {
                    let local: CGPoint = msg_send![view, convertPoint: point, fromView: key];
                    let local = Some([local.x, local.y]);
                    let parent: *mut AnyObject = msg_send![view, superview];
                    if !parent.is_null() && class_name(parent).ends_with("GpuOverlayView") {
                        let app = text(msg_send![view, automationAppId]);
                        let app_id = (!app.is_empty()).then_some(app);
                        return Ok((
                            Receiver::Feedback {
                                app_id,
                                label: "feedback layer".into(),
                            },
                            local,
                        ));
                    }
                    let app_id = text(msg_send![view, automationAppId]);
                    let page_instance_id = text(msg_send![view, automationPageInstanceId]);
                    if page_instance_id.is_empty() {
                        return Ok((
                            Receiver::Other {
                                label: "a GPU view of no page".into(),
                            },
                            None,
                        ));
                    }
                    return Ok((
                        Receiver::Page {
                            app_id,
                            page_instance_id,
                            label: "GPU page".into(),
                        },
                        local,
                    ));
                }
                let name = class_name(view);
                if name.contains("Alert")
                    || name.contains("Keyboard")
                    || name.contains("RemoteView")
                {
                    return Ok((Receiver::System { label: name }, None));
                }
                if name.contains("DimmingView") {
                    return Ok((Receiver::Other { label: name }, None));
                }
                if is_web_view(view) {
                    return Ok((web_view_page(view), None));
                }
                if name.contains("NavigationBar")
                    || name.contains("TabBar")
                    || name.contains("LxChromeProbe")
                    || name.contains("Capsule")
                {
                    return Ok((Receiver::Chrome { label: name }, None));
                }
                view = msg_send![view, superview];
            }
            let window: *mut AnyObject = msg_send![hit, window];
            let label = if window.is_null() {
                class_name(hit)
            } else {
                class_name(window)
            };
            Ok((
                Receiver::Other {
                    label: format!("{} in {label}", class_name(hit)),
                },
                None,
            ))
        }
    }

    pub(super) async fn input_receiver(
        target: GestureTarget,
        at: [f64; 2],
    ) -> Result<crate::traits::gesture::InputReceiver, Error> {
        on_main(move || unsafe {
            let key = key_window().ok_or("no key window")?;
            let point = match &target {
                GestureTarget::Window { .. } => CGPoint { x: at[0], y: at[1] },
                GestureTarget::Page { .. } => {
                    let view = page_view(&target)? as *mut AnyObject;
                    msg_send![view, convertPoint: CGPoint { x: at[0], y: at[1] }, toView: key]
                }
            };
            let (receiver, local_point) = receiver_at(point)?;
            Ok(crate::traits::gesture::InputReceiver {
                window_point: [point.x, point.y],
                receiver,
                local_point,
            })
        })
        .await
    }

    enum Pressable {
        Probe(*mut AnyObject),
        AlertAction(String),
        Control(*mut AnyObject),
        /// The dimmed area a sheet presentation lays over what is behind it.
        SheetOutside,
    }

    /// The front-most SwiftUI chrome probe with a press, or system alert action, under window
    /// point `point`, across the app's windows.
    unsafe fn front_pressable(key: *mut AnyObject, point: CGPoint) -> Option<Pressable> {
        unsafe fn walk(
            view: *mut AnyObject,
            at: CGPoint,
            space: *mut AnyObject,
            found: &mut Option<Pressable>,
        ) {
            unsafe {
                let hidden: bool = msg_send![view, isHidden];
                let alpha: f64 = msg_send![view, alpha];
                if hidden || alpha <= 0.01 {
                    return;
                }
                let bounds: CGRect = msg_send![view, bounds];
                let r: CGRect = msg_send![view, convertRect: bounds, toCoordinateSpace: space];
                let inside = at.x >= r.origin.x
                    && at.y >= r.origin.y
                    && at.x < r.origin.x + r.size.width
                    && at.y < r.origin.y + r.size.height;
                // A GPU page covers what is behind it; of its own views only the host's
                // recovery panel takes a press.
                if is_gpu_page(view) {
                    if inside {
                        *found = None;
                    }
                    let subviews: *mut AnyObject = msg_send![view, subviews];
                    let count: usize = msg_send![subviews, count];
                    for index in 0..count {
                        let child: *mut AnyObject = msg_send![subviews, objectAtIndex: index];
                        if text(msg_send![child, accessibilityIdentifier]) == "lx-recovery" {
                            walk(child, at, space, found);
                        }
                    }
                    return;
                }
                let name = class_name(view);
                if name.contains("WKWebView") {
                    return;
                }
                // UIKit's own dimming view takes no press from code; the sheet over it is
                // walked after it, so a tap on the sheet still lands there.
                if name.contains("DimmingView") {
                    if inside {
                        *found = Some(Pressable::SheetOutside);
                    }
                    return;
                }
                // UIKit's hit test passes over a control that is still animating in (a sheet
                // sliding up); a listed control is pressed where it is laid out.
                let control: bool = msg_send![view, isKindOfClass: objc2::class!(UIControl)];
                if control {
                    if inside {
                        *found = Some(Pressable::Control(view));
                    }
                    return;
                }
                let probe = name == "LxChromeProbe";
                let action = name.contains("AlertControllerActionView");
                if probe || action {
                    if inside && probe && text(msg_send![view, chromeRole]) != "text" {
                        *found = Some(Pressable::Probe(view));
                    }
                    if inside && action {
                        let mut title = text(msg_send![view, accessibilityLabel]);
                        if title.trim().is_empty() {
                            title = label_texts(view);
                        }
                        *found = Some(Pressable::AlertAction(title.trim().to_owned()));
                    }
                    return;
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                for index in 0..count {
                    walk(msg_send![subviews, objectAtIndex: index], at, space, found);
                }
            }
        }
        unsafe {
            let screen: *mut AnyObject = msg_send![key, screen];
            let space: *mut AnyObject = msg_send![screen, coordinateSpace];
            let at: CGPoint = msg_send![key, convertPoint: point, toCoordinateSpace: space];
            let mut found = None;
            for window in app_windows() {
                walk(window, at, space, &mut found);
            }
            found
        }
    }

    /// Collect all windows from connected `UIWindowScene`s (falling back to `[app windows]`).
    unsafe fn app_windows() -> Vec<*mut AnyObject> {
        unsafe {
            let app: *mut AnyObject = msg_send![objc2::class!(UIApplication), sharedApplication];
            let mut out = Vec::new();
            let scenes: *mut AnyObject = msg_send![app, connectedScenes];
            if !scenes.is_null() {
                let all: *mut AnyObject = msg_send![scenes, allObjects];
                let scene_count: usize = msg_send![all, count];
                for i in 0..scene_count {
                    let scene: *mut AnyObject = msg_send![all, objectAtIndex: i];
                    let is_window_scene: bool =
                        msg_send![scene, isKindOfClass: objc2::class!(UIWindowScene)];
                    if !is_window_scene {
                        continue;
                    }
                    let windows: *mut AnyObject = msg_send![scene, windows];
                    let count: usize = msg_send![windows, count];
                    for index in 0..count {
                        out.push(msg_send![windows, objectAtIndex: index]);
                    }
                }
            }
            if out.is_empty() {
                let windows: *mut AnyObject = msg_send![app, windows];
                let count: usize = msg_send![windows, count];
                for index in 0..count {
                    out.push(msg_send![windows, objectAtIndex: index]);
                }
            }
            out
        }
    }

    /// The text of a view's labels, in order.
    unsafe fn label_texts(view: *mut AnyObject) -> String {
        unsafe {
            let label: bool = msg_send![view, isKindOfClass: objc2::class!(UILabel)];
            if label {
                return text(msg_send![view, text]);
            }
            let subviews: *mut AnyObject = msg_send![view, subviews];
            let count: usize = msg_send![subviews, count];
            (0..count)
                .map(|i| label_texts(msg_send![subviews, objectAtIndex: i]))
                .filter(|t| !t.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        }
    }

    fn key_window() -> Option<*mut AnyObject> {
        unsafe {
            let mut fallback = None;
            for window in app_windows() {
                let key: bool = msg_send![window, isKeyWindow];
                if key {
                    return Some(window);
                }
                fallback.get_or_insert(window);
            }
            fallback
        }
    }

    fn text(value: *const AnyObject) -> String {
        if value.is_null() {
            return String::new();
        }
        unsafe { (*(value as *const objc2_foundation::NSString)).to_string() }
    }

    fn class_name(view: *mut AnyObject) -> String {
        unsafe { (*view).class() }
            .name()
            .to_string_lossy()
            .into_owned()
    }

    /// Host chrome in the app's windows, in key-window points: bar and tab buttons, the
    /// capsule, dialogs and action sheets, a toast, and the recovery panel over a GPU page.
    /// Page content (WebKit, a GPU page's own nodes) is not read.
    pub(super) async fn chrome_elements(
        scope: Option<String>,
    ) -> Result<Vec<crate::traits::gesture::ChromeElement>, Error> {
        use crate::traits::gesture::ChromeElement;
        unsafe fn visible(view: *mut AnyObject) -> bool {
            unsafe {
                let hidden: bool = msg_send![view, isHidden];
                let alpha: f64 = msg_send![view, alpha];
                !hidden && alpha > 0.01
            }
        }
        /// The visible text of a view's subtree, in order.
        unsafe fn texts(view: *mut AnyObject) -> String {
            unsafe {
                if !visible(view) {
                    return String::new();
                }
                let label: bool = msg_send![view, isKindOfClass: objc2::class!(UILabel)];
                if label {
                    return text(msg_send![view, text]);
                }
                let subviews: *mut AnyObject = msg_send![view, subviews];
                let count: usize = msg_send![subviews, count];
                (0..count)
                    .map(|i| texts(msg_send![subviews, objectAtIndex: i]))
                    .filter(|t| !t.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        }
        struct Reader {
            screen: *mut AnyObject,
            scope: Option<String>,
            out: Vec<ChromeElement>,
        }
        impl Reader {
            /// `rect` in the screen's space, as key-window points (the key window fills it).
            unsafe fn push(
                &mut self,
                label: String,
                role: &str,
                area: &str,
                selected: bool,
                rect: CGRect,
            ) {
                let label = label.trim().to_owned();
                // A control with no size yet would send a tap to the window's corner, and one off
                // the screen (a bar button laid out outside it) is not on view.
                let screen: CGRect = unsafe { msg_send![self.screen, bounds] };
                let on_screen = rect.origin.x < screen.origin.x + screen.size.width
                    && rect.origin.y < screen.origin.y + screen.size.height
                    && rect.origin.x + rect.size.width > screen.origin.x
                    && rect.origin.y + rect.size.height > screen.origin.y;
                if label.is_empty()
                    || rect.size.width <= 0.0
                    || rect.size.height <= 0.0
                    || !on_screen
                {
                    return;
                }
                if self.scope.as_deref().is_some_and(|s| s != area) {
                    return;
                }
                self.out.push(ChromeElement {
                    label,
                    role: role.into(),
                    scope: area.into(),
                    selected,
                    bounds: [
                        rect.origin.x,
                        rect.origin.y,
                        rect.size.width,
                        rect.size.height,
                    ],
                });
            }
            unsafe fn frame(&self, view: *mut AnyObject) -> CGRect {
                unsafe {
                    let bounds: CGRect = msg_send![view, bounds];
                    msg_send![view, convertRect: bounds, toCoordinateSpace: self.screen]
                }
            }
            unsafe fn visit(&mut self, view: *mut AnyObject, area: &str) {
                unsafe {
                    // A modal hides what it covers from VoiceOver; a finger cannot reach it either.
                    let silenced: bool = msg_send![view, accessibilityElementsHidden];
                    if !visible(view) || silenced {
                        return;
                    }
                    let name = class_name(view);
                    if name.contains("WKWebView") {
                        return;
                    }
                    // A GPU page's own content is not chrome; the host's recovery panel over it is.
                    if is_gpu_page(view) {
                        // A panel added this run loop has no frame of its own until the page
                        // lays it out, and its buttons none inside it.
                        let _: () = msg_send![view, layoutIfNeeded];
                        let subviews: *mut AnyObject = msg_send![view, subviews];
                        let count: usize = msg_send![subviews, count];
                        for index in 0..count {
                            let child: *mut AnyObject = msg_send![subviews, objectAtIndex: index];
                            if text(msg_send![child, accessibilityIdentifier]) == "lx-recovery" {
                                self.visit(child, "window");
                            }
                        }
                        return;
                    }
                    let here = if name.contains("TabBar") {
                        let _: () = msg_send![view, layoutIfNeeded];
                        "tabBar"
                    } else if name.contains("NavigationBar") {
                        let _: () = msg_send![view, layoutIfNeeded];
                        "navigationBar"
                    } else if name.contains("Capsule") {
                        let _: () = msg_send![view, layoutIfNeeded];
                        "capsule"
                    } else {
                        area
                    };
                    // SwiftUI draws the bars, the capsule and a toast without UIKit views; each
                    // of their elements has a probe view behind it.
                    if name == "LxChromeProbe" {
                        let rect = self.frame(view);
                        let selected: bool = msg_send![view, chromeSelected];
                        self.push(
                            text(msg_send![view, chromeLabel]),
                            &text(msg_send![view, chromeRole]),
                            here,
                            selected,
                            rect,
                        );
                        return;
                    }
                    let control: bool = msg_send![view, isKindOfClass: objc2::class!(UIControl)];
                    // A system alert's actions are views, not controls.
                    let action = name.contains("AlertControllerActionView");
                    if control || action {
                        let mut label = text(msg_send![view, accessibilityLabel]);
                        if label.trim().is_empty() {
                            label = texts(view);
                        }
                        let role = if here == "tabBar" { "tab" } else { "button" };
                        let selected: bool = control && msg_send![view, isSelected];
                        let rect = self.frame(view);
                        self.push(label, role, here, selected, rect);
                        return;
                    }
                    // Text the host draws outside pages and bars (a dialog's title and message).
                    let label: bool = msg_send![view, isKindOfClass: objc2::class!(UILabel)];
                    if here == "window" && label {
                        let rect = self.frame(view);
                        self.push(text(msg_send![view, text]), "text", here, false, rect);
                        return;
                    }
                    let subviews: *mut AnyObject = msg_send![view, subviews];
                    let count: usize = msg_send![subviews, count];
                    for index in 0..count {
                        self.visit(msg_send![subviews, objectAtIndex: index], here);
                    }
                }
            }
        }
        on_main(move || {
            let key = key_window().ok_or("no key window")?;
            unsafe {
                let screen: *mut AnyObject = msg_send![key, screen];
                let space: *mut AnyObject = msg_send![screen, coordinateSpace];
                let mut reader = Reader {
                    screen: space,
                    scope,
                    out: Vec::new(),
                };
                // Every window of the app, back to front: a toast has a window of its own.
                for window in app_windows() {
                    // The keyboard is the system's, not the host's.
                    let name = class_name(window);
                    if name.contains("Keyboard") || name.contains("TextEffects") {
                        continue;
                    }
                    reader.visit(window, "window");
                }
                Ok(reader.out)
            }
        })
        .await
    }

    /// A GPU page's pull-to-refresh indicator; `None` when the page has none.
    pub(super) async fn pull_refresh_indicator(
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<crate::traits::gesture::PullRefreshIndicator>, Error> {
        use crate::traits::gesture::PullRefreshIndicator;
        use std::ffi::{CString, c_char, c_void};
        type StateFn = unsafe extern "C" fn(
            *const c_char,
            *const c_char,
            *mut c_char,
            isize,
            *mut f64,
        ) -> bool;
        unsafe extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        }
        const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
        let app = CString::new(app_id).map_err(|e| Error::invalid_arg(e.to_string()))?;
        let tag = CString::new(webtag).map_err(|e| Error::invalid_arg(e.to_string()))?;
        on_main(move || {
            let symbol = unsafe { dlsym(RTLD_DEFAULT, c"lx_ios_pull_refresh_state".as_ptr()) };
            if symbol.is_null() {
                return Err("this host has no iOS pull-to-refresh".to_string());
            }
            let read: StateFn = unsafe { std::mem::transmute(symbol) };
            let mut phase = [0 as c_char; 16];
            let mut offset = 0.0;
            let found = unsafe {
                read(
                    app.as_ptr(),
                    tag.as_ptr(),
                    phase.as_mut_ptr(),
                    phase.len() as isize,
                    &mut offset,
                )
            };
            if !found {
                return Ok(None);
            }
            let phase = unsafe { std::ffi::CStr::from_ptr(phase.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            Ok(Some(PullRefreshIndicator { phase, offset }))
        })
        .await
    }
}
