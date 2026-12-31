//! One native XComponent node per page, mounted in an ArkTS `ContentSlot`. ArkUI calls
//! back on the main thread: surface lifetime, touch, keys, focus and display frames.
use crate::{accessibility, pages, surface::NativeWindow, sys};
use lingxia_view::interaction::view::{
    Key, Magnify, Modifiers, Pointer, PointerButton, PointerKind, PointerPhase, Wheel, WheelPhase,
};
use lingxia_view::platform::Clock;
use lingxia_view::text::caret::CaretKey;
use std::ffi::{CString, c_void};
use std::sync::OnceLock;

/// Touch slop and the slowest fling, in virtual pixels (ArkUI's pan and fling defaults).
pub(crate) const SLOP_VP: f32 = 8.0;
pub(crate) const MIN_FLING_VP: f32 = 50.0;
/// Velocity looks this far back from the last sample.
const VELOCITY_WINDOW_NS: i64 = 100_000_000;

fn api() -> Result<&'static sys::ArkUI_NativeNodeAPI_1, String> {
    static API: OnceLock<usize> = OnceLock::new();
    let api = *API.get_or_init(|| {
        // SAFETY: queried by its published name; the table lives for the process.
        unsafe {
            sys::OH_ArkUI_QueryModuleInterfaceByName(
                sys::ARKUI_NATIVE_NODE,
                c"ArkUI_NativeNodeAPI_1".as_ptr(),
            ) as usize
        }
    });
    // SAFETY: a non-null result is the `ArkUI_NativeNodeAPI_1` table.
    unsafe { (api as *const sys::ArkUI_NativeNodeAPI_1).as_ref() }
        .ok_or_else(|| "VIEW_SURFACE: no ArkUI native node API".into())
}

/// A touch pointer from its down to its up: ArkUI's id, its kind, its recent samples.
pub(crate) struct Tracked {
    id: i32,
    kind: PointerKind,
    velocity: Velocity,
}

/// Recent touch samples for the release velocity, device pixels and nanoseconds.
#[derive(Default)]
pub(crate) struct Velocity(Vec<(i64, f32, f32)>);

impl Velocity {
    pub(crate) fn add(&mut self, time: i64, x: f32, y: f32) {
        self.0.retain(|(t, ..)| time - t <= VELOCITY_WINDOW_NS);
        self.0.push((time, x, y));
    }

    /// Least-squares slope over the window, pixels per second.
    pub(crate) fn estimate(&self) -> [f32; 2] {
        let n = self.0.len() as f64;
        if n < 2.0 {
            return [0.0; 2];
        }
        let t0 = self.0[0].0;
        let ts: Vec<f64> = self.0.iter().map(|(t, ..)| (t - t0) as f64 / 1e9).collect();
        let mean_t = ts.iter().sum::<f64>() / n;
        let slope = |values: Vec<f64>| {
            let mean_v = values.iter().sum::<f64>() / n;
            let (mut num, mut den) = (0.0, 0.0);
            for (t, v) in ts.iter().zip(&values) {
                num += (t - mean_t) * (v - mean_v);
                den += (t - mean_t).powi(2);
            }
            if den > 0.0 { (num / den) as f32 } else { 0.0 }
        };
        [
            slope(self.0.iter().map(|s| f64::from(s.1)).collect()),
            slope(self.0.iter().map(|s| f64::from(s.2)).collect()),
        ]
    }
}

pub(crate) struct Node {
    token: i64,
    pub(crate) handle: sys::ArkUI_NodeHandle,
    pub(crate) content: sys::ArkUI_NodeContentHandle,
    pub(crate) texture: bool,
    holder: *mut sys::OH_ArkUI_SurfaceHolder,
    callback: *mut sys::OH_ArkUI_SurfaceCallback,
    pub(crate) provider: *mut sys::ArkUI_AccessibilityProvider,
}

const SURFACE_EVENTS: [i32; 7] = [
    sys::NODE_TOUCH_EVENT,
    sys::NODE_ON_FOCUS,
    sys::NODE_ON_BLUR,
    sys::NODE_ON_HOVER,
    sys::NODE_ON_MOUSE,
    sys::NODE_ON_AXIS,
    sys::NODE_ON_KEY_EVENT,
];

const TEXTURE_EVENTS: [i32; 8] = [
    sys::NODE_TOUCH_EVENT,
    sys::NODE_ON_TOUCH_INTERCEPT,
    sys::NODE_ON_FOCUS,
    sys::NODE_ON_BLUR,
    sys::NODE_ON_HOVER,
    sys::NODE_ON_MOUSE,
    sys::NODE_ON_AXIS,
    sys::NODE_ON_KEY_EVENT,
];

impl Node {
    /// Creates the page's XComponent node and adds it to `content`. Pages use `SURFACE` by
    /// default so RenderService scans out without an extra ArkUI composition pass; `texture`
    /// switches to `TEXTURE` only while `<webview>` cutouts sit beneath the page.
    pub(crate) fn mount(
        token: i64,
        content: sys::ArkUI_NodeContentHandle,
        texture: bool,
    ) -> Result<Self, String> {
        let api = api()?;
        let user = token as usize as *mut c_void;
        let id = CString::new(format!("lingxia-gpu-{token}")).expect("digits");
        // SAFETY: main thread; every handle is checked and owned by the returned node.
        unsafe {
            let mut handle = if texture {
                (api.create_node)(sys::ARKUI_NODE_XCOMPONENT_TEXTURE)
            } else {
                std::ptr::null_mut()
            };
            let is_surface = handle.is_null();
            if is_surface {
                handle = (api.create_node)(sys::ARKUI_NODE_XCOMPONENT);
            }
            if handle.is_null() {
                return Err("VIEW_SURFACE: XComponent node creation failed".into());
            }
            let string = |s: &CString| sys::ArkUI_AttributeItem {
                value: std::ptr::null(),
                size: 0,
                string: s.as_ptr(),
                object: std::ptr::null_mut(),
            };
            let number = |v: &sys::ArkUI_NumberValue| sys::ArkUI_AttributeItem {
                value: v,
                size: 1,
                string: std::ptr::null(),
                object: std::ptr::null_mut(),
            };
            let full = sys::ArkUI_NumberValue { f32: 1.0 };
            let yes = sys::ArkUI_NumberValue { i32: 1 };
            (api.set_attribute)(handle, sys::NODE_XCOMPONENT_ID, &string(&id));
            if is_surface {
                let surface = sys::ArkUI_NumberValue {
                    i32: sys::ARKUI_XCOMPONENT_TYPE_SURFACE,
                };
                (api.set_attribute)(handle, sys::NODE_XCOMPONENT_TYPE, &number(&surface));
                // Rotation animates the node through intermediate sizes while it still
                // shows a complete GPU frame. Keep that frame's aspect throughout.
                let fit = sys::ArkUI_NumberValue {
                    i32: sys::ARKUI_RENDER_FIT_RESIZE_CONTAIN,
                };
                let code = (api.set_attribute)(handle, sys::NODE_RENDER_FIT, &number(&fit));
                if code != 0 {
                    log::warn!(target: "lingxia_view", "VIEW_SURFACE: render fit refused ({code})");
                }
            } else {
                let transparent = sys::ArkUI_NumberValue { u32: 0x0000_0000 };
                (api.set_attribute)(handle, sys::NODE_BACKGROUND_COLOR, &number(&transparent));
            }
            (api.set_attribute)(handle, sys::NODE_WIDTH_PERCENT, &number(&full));
            (api.set_attribute)(handle, sys::NODE_HEIGHT_PERCENT, &number(&full));
            (api.set_attribute)(handle, sys::NODE_FOCUSABLE, &number(&yes));
            // ArkUI only routes hardware keys to a focused node, and touch focuses nothing by default.
            (api.set_attribute)(handle, sys::NODE_FOCUS_ON_TOUCH, &number(&yes));
            // The page runs its own input connection; the XComponent must not raise one.
            sys::OH_ArkUI_XComponent_SetNeedSoftKeyboard(handle, false);
            let events: &[i32] = if is_surface {
                &SURFACE_EVENTS
            } else {
                &TEXTURE_EVENTS
            };
            for &kind in events {
                let code = (api.register_node_event)(handle, kind, 0, user);
                if code != 0 {
                    log::warn!(target: "lingxia_view", "VIEW_INPUT: node event {kind} refused ({code})");
                }
            }
            let code = (api.add_node_event_receiver)(handle, on_event);
            if code != 0 {
                log::warn!(target: "lingxia_view", "VIEW_INPUT: node event receiver refused ({code})");
            }

            let holder = sys::OH_ArkUI_SurfaceHolder_Create(handle);
            let callback = sys::OH_ArkUI_SurfaceCallback_Create();
            sys::OH_ArkUI_SurfaceHolder_SetUserData(holder, user);
            sys::OH_ArkUI_SurfaceCallback_SetSurfaceCreatedEvent(callback, surface_created);
            sys::OH_ArkUI_SurfaceCallback_SetSurfaceChangedEvent(callback, surface_changed);
            sys::OH_ArkUI_SurfaceCallback_SetSurfaceDestroyedEvent(callback, surface_destroyed);
            sys::OH_ArkUI_SurfaceCallback_SetSurfaceShowEvent(callback, surface_shown);
            sys::OH_ArkUI_SurfaceCallback_SetSurfaceHideEvent(callback, surface_hidden);
            sys::OH_ArkUI_SurfaceHolder_AddSurfaceCallback(holder, callback);

            let provider = sys::OH_ArkUI_AccessibilityProvider_Create(handle);
            if !provider.is_null() {
                accessibility::attach(token, provider)?;
            }
            let code = sys::OH_ArkUI_NodeContent_AddNode(content, handle);
            if code != 0 {
                return Err(format!(
                    "VIEW_SURFACE: ContentSlot refused the node ({code})"
                ));
            }
            Ok(Self {
                token,
                handle,
                content,
                texture: !is_surface,
                holder,
                callback,
                provider,
            })
        }
    }
}

/// Ask for one display frame for page `token`; any thread (the host asks from its worker).
pub(crate) fn request_frame(token: i64) {
    vsync::request(token);
}

/// One display-synchronized callback per frame for every page that asked. The vsync
/// callback runs on its own thread, so it posts the frame to the main thread.
mod vsync {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    static WANTED: Mutex<Vec<i64>> = Mutex::new(Vec::new());
    static PENDING: AtomicBool = AtomicBool::new(false);

    fn source() -> Option<*mut sys::OH_NativeVSync> {
        static VSYNC: OnceLock<usize> = OnceLock::new();
        let vsync = *VSYNC.get_or_init(|| {
            let name = c"lingxia-view";
            // SAFETY: a NUL-terminated name and its length.
            unsafe { sys::OH_NativeVSync_Create(name.as_ptr(), name.count_bytes() as u32) as usize }
        });
        (vsync != 0).then_some(vsync as *mut sys::OH_NativeVSync)
    }

    unsafe extern "C" fn fired(timestamp: i64, _data: *mut c_void) {
        PENDING.store(false, Ordering::Release);
        let mut period = 0i64;
        // SAFETY: the process-lifetime source and a live out-pointer.
        let known = source()
            .is_some_and(|vsync| unsafe { sys::OH_NativeVSync_GetPeriod(vsync, &mut period) == 0 });
        // The frame drawn for this vsync shows on the next one.
        let display = (known && period > 0).then_some((timestamp + period, period));
        crate::dispatch::post_main(Box::new(move || {
            let tokens = std::mem::take(&mut *WANTED.lock().unwrap_or_else(|p| p.into_inner()));
            for token in tokens {
                pages::with(token, |host| host.adapter().display_frame(host, display));
            }
        }));
    }

    pub(super) fn request(token: i64) {
        {
            let mut wanted = WANTED.lock().unwrap_or_else(|p| p.into_inner());
            if !wanted.contains(&token) {
                wanted.push(token);
            }
        }
        if PENDING.swap(true, Ordering::AcqRel) {
            return;
        }
        let Some(vsync) = source() else {
            PENDING.store(false, Ordering::Release);
            return log::warn!(target: "lingxia_view", "VIEW_VSYNC: no display sync");
        };
        // SAFETY: the vsync source lives for the process; the callback ignores its data.
        let code = unsafe { sys::OH_NativeVSync_RequestFrame(vsync, fired, std::ptr::null_mut()) };
        if code != 0 {
            PENDING.store(false, Ordering::Release);
            log::warn!(target: "lingxia_view", "VIEW_VSYNC: frame request refused ({code})");
        }
    }
}

/// Asks ArkUI for the focus, and with it for the hardware keys. A node out of sight gets none.
pub(crate) fn take_focus(token: i64, node: sys::ArkUI_NodeHandle) {
    if focus::holds(token) {
        return crate::ime::returned(token);
    }
    let Ok(api) = api() else { return };
    let yes = sys::ArkUI_NumberValue { i32: 1 };
    let item = sys::ArkUI_AttributeItem {
        value: &yes,
        size: 1,
        string: std::ptr::null(),
        object: std::ptr::null_mut(),
    };
    // SAFETY: main thread; the node of a live page.
    unsafe { (api.set_attribute)(node, sys::NODE_FOCUS_STATUS, &item) };
}

impl Drop for Node {
    fn drop(&mut self) {
        focus::lost(self.token);
        let Ok(api) = api() else { return };
        // SAFETY: main thread; releases what `mount` created, in reverse.
        unsafe {
            if !self.provider.is_null() {
                sys::OH_ArkUI_AccessibilityProvider_Dispose(self.provider);
            }
            sys::OH_ArkUI_NodeContent_RemoveNode(self.content, self.handle);
            let events: &[i32] = if self.texture {
                &TEXTURE_EVENTS
            } else {
                &SURFACE_EVENTS
            };
            for &kind in events {
                (api.unregister_node_event)(self.handle, kind);
            }
            (api.remove_node_event_receiver)(self.handle, on_event);
            sys::OH_ArkUI_SurfaceHolder_Dispose(self.holder);
            sys::OH_ArkUI_SurfaceCallback_Dispose(self.callback);
            (api.dispose_node)(self.handle);
        }
    }
}

fn holder_token(holder: *mut sys::OH_ArkUI_SurfaceHolder) -> i64 {
    // SAFETY: user data set in `mount` to the page token.
    unsafe { sys::OH_ArkUI_SurfaceHolder_GetUserData(holder) as usize as i64 }
}

unsafe extern "C" fn surface_created(holder: *mut sys::OH_ArkUI_SurfaceHolder) {
    let token = holder_token(holder);
    let transparent = pages::with(token, |host| host.adapter().wants_texture()).unwrap_or(false);
    // SAFETY: ArkUI's live holder.
    let window = NativeWindow::retain(
        unsafe { sys::OH_ArkUI_XComponent_GetNativeWindow(holder) },
        transparent,
    );
    pages::with(token, |host| match window {
        Some(window) => host.adapter().surface_created(host, window),
        None => {
            log::warn!(target: "lingxia_view", "VIEW_SURFACE: page {token} has no native window")
        }
    });
}

unsafe extern "C" fn surface_changed(
    holder: *mut sys::OH_ArkUI_SurfaceHolder,
    width: u64,
    height: u64,
) {
    pages::with(holder_token(holder), |host| {
        host.adapter()
            .surface_resized(host, width as u32, height as u32)
    });
}

unsafe extern "C" fn surface_destroyed(holder: *mut sys::OH_ArkUI_SurfaceHolder) {
    pages::with(holder_token(holder), |host| {
        host.adapter().surface_destroyed(host)
    });
}

unsafe extern "C" fn surface_shown(holder: *mut sys::OH_ArkUI_SurfaceHolder) {
    pages::with(holder_token(holder), |host| {
        host.adapter().surface_shown(host)
    });
}

unsafe extern "C" fn surface_hidden(holder: *mut sys::OH_ArkUI_SurfaceHolder) {
    pages::with(holder_token(holder), |host| {
        host.adapter().surface_hidden(host)
    });
}

unsafe extern "C" fn on_event(event: *mut sys::ArkUI_NodeEvent) {
    // SAFETY: ArkUI's live event for this call.
    let (kind, token, input) = unsafe {
        (
            sys::OH_ArkUI_NodeEvent_GetEventType(event),
            sys::OH_ArkUI_NodeEvent_GetUserData(event) as usize as i64,
            sys::OH_ArkUI_NodeEvent_GetInputEvent(event),
        )
    };
    pages::with(token, |host| match kind {
        sys::NODE_ON_TOUCH_INTERCEPT if !input.is_null() => touch_intercept(host, token, input),
        sys::NODE_TOUCH_EVENT if !input.is_null() => touch(host, input),
        sys::NODE_ON_FOCUS => focus::gained(host, token),
        sys::NODE_ON_BLUR => {
            focus::lost(token);
            crate::ime::left(token);
            host.focus_left()
        }
        sys::NODE_ON_KEY_EVENT if !input.is_null() => key(host, token, input),
        sys::NODE_ON_MOUSE if !input.is_null() => mouse(host, input),
        sys::NODE_ON_AXIS if !input.is_null() => axis(host, input),
        sys::NODE_ON_HOVER => {
            let left = host.adapter().mouse().over(hovering(event));
            if left {
                host.hover(None)
            }
        }
        _ => {}
    });
}

/// ArkUI focuses the node on a touch, on a page or tab switch and when the window returns, as
/// well as by Tab. Only a key walks focus into the page, and only the shell can tell which it was.
pub(crate) mod focus {
    use super::pages;
    use std::cell::Cell;

    thread_local! {
        /// The page whose node holds ArkUI focus; 0 when none does. Main thread only.
        static HOLDER: Cell<i64> = const { Cell::new(0) };
    }

    pub(super) fn gained(host: &pages::Host, token: i64) {
        HOLDER.set(token);
        crate::ime::returned(token);
        host.adapter().shell.focus_gained(token);
    }

    pub(super) fn holds(token: i64) -> bool {
        HOLDER.get() == token
    }

    pub(super) fn lost(token: i64) {
        if HOLDER.get() == token {
            HOLDER.set(0);
        }
    }

    /// The shell's answer to `Shell::focus_gained`: a key moved focus to the page, which still
    /// holds it.
    pub(crate) fn by_key(token: i64) {
        // An editor that kept the input method kept its place, too.
        if HOLDER.get() == token && !crate::ime::editing(token) {
            pages::with(token, |host| host.focus_entered(false));
        }
    }
}

/// Passes touches that land inside an uncovered `<webview>` hole directly to the sibling
/// `LingXiaWebView` underneath `ContentSlot`, while keeping View overlays and dialogs opaque.
fn touch_intercept(host: &pages::Host, token: i64, input: *mut sys::ArkUI_UIInputEvent) {
    // SAFETY: the live input event of this callback.
    let (x, y) = unsafe {
        (
            sys::OH_ArkUI_PointerEvent_GetX(input),
            sys::OH_ArkUI_PointerEvent_GetY(input),
        )
    };
    let scale = host.adapter().placement().0;
    let mode = if host.webview_at([x * scale, y * scale]).is_some() {
        crate::ime::disconnect(token);
        host.hover(None);
        sys::HTM_NONE
    } else {
        sys::HTM_DEFAULT
    };
    // SAFETY: as above.
    unsafe {
        sys::OH_ArkUI_PointerEvent_SetInterceptHitTestMode(input, mode);
    }
}

/// Primary presses also arrive as touches. Only the mouse callback identifies middle.
fn mouse(host: &pages::Host, input: *mut sys::ArkUI_UIInputEvent) {
    use crate::mouse::Route;
    // SAFETY: the live mouse event of this callback.
    let (action, button, time, x, y) = unsafe {
        (
            sys::OH_ArkUI_MouseEvent_GetMouseAction(input),
            sys::OH_ArkUI_MouseEvent_GetMouseButton(input),
            sys::OH_ArkUI_UIInputEvent_GetEventTime(input),
            sys::OH_ArkUI_PointerEvent_GetX(input),
            sys::OH_ArkUI_PointerEvent_GetY(input),
        )
    };
    let adapter = host.adapter();
    let scale = adapter.placement().0;
    let (x, y) = (x * scale, y * scale);
    let middle = |phase| {
        let age = u64::try_from(monotonic_ns() - time).unwrap_or(0);
        let taken = host.pointer(Pointer {
            phase,
            // ArkUI touch ids occupy the low 32 bits.
            id: u64::MAX,
            kind: PointerKind::Mouse,
            button: PointerButton::Middle,
            x,
            y,
            modifiers: modifiers(input),
            slop: SLOP_VP * scale,
            time: (time > 0).then(|| {
                adapter
                    .now()
                    .saturating_sub(std::time::Duration::from_nanos(age))
            }),
            ..Pointer::default()
        });
        let outside = adapter.mouse().ended_outside();
        if outside {
            host.hover(None);
        }
        taken
    };
    let lost = pressed_buttons(input).is_some_and(|held| adapter.mouse().lost(action, &held));
    if lost {
        middle(PointerPhase::Cancel);
    }
    let route = adapter.mouse().route(action, button);
    match route {
        Route::Hover => host.hover(Some([x, y])),
        Route::Leave => host.hover(None),
        Route::Ignore => {}
        Route::Middle(phase) => {
            if !middle(phase) && phase == PointerPhase::Down {
                adapter.mouse().refused();
                host.hover(Some([x, y]));
            }
        }
    }
}

/// The mouse buttons down at this event, when ArkUI can say.
fn pressed_buttons(input: *const sys::ArkUI_UIInputEvent) -> Option<Vec<i32>> {
    let mut buttons = [0; 8];
    let mut len = buttons.len() as i32;
    // SAFETY: the live mouse event of this callback and the buffer of the supplied length.
    let status = unsafe {
        sys::OH_ArkUI_MouseEvent_GetPressedButtons(input, buttons.as_mut_ptr(), &mut len)
    };
    (status == 0).then(|| buttons.get(..len as usize).map(<[i32]>::to_vec))?
}

/// Whether a hover event says the pointer is over the node rather than leaving it.
fn hovering(event: *mut sys::ArkUI_NodeEvent) -> bool {
    // SAFETY: ArkUI's live event; a hover event carries a component event.
    unsafe {
        let component = sys::OH_ArkUI_NodeEvent_GetNodeComponentEvent(event);
        !component.is_null() && (*component).data[0].i32 != 0
    }
}

// The modifier mask has no Meta bit. The pressed key codes include both Meta keys.
fn space_meta(input: *const sys::ArkUI_UIInputEvent) -> Option<bool> {
    let mut codes = [0; 32];
    let mut len = codes.len() as i32;
    // SAFETY: the live key callback and the buffer of the supplied length.
    unsafe {
        if sys::OH_ArkUI_UIInputEvent_GetPressedKeys(input, codes.as_mut_ptr(), &mut len) != 0 {
            return None;
        }
    }
    Some(codes.get(..len as usize)?.iter().any(|&code| {
        matches!(
            code,
            sys::ARKUI_KEYCODE_META_LEFT | sys::ARKUI_KEYCODE_META_RIGHT
        )
    }))
}

/// A hardware key the View uses; an unmapped key, Back among them, stays with ArkUI.
fn key(host: &pages::Host, page: i64, input: *mut sys::ArkUI_UIInputEvent) {
    let mut modifiers = 0u64;
    let mut caps = false;
    // SAFETY: the live key event of this callback.
    let (kind, code) = unsafe {
        sys::OH_ArkUI_UIInputEvent_GetModifierKeyStates(input, &mut modifiers);
        sys::OH_ArkUI_KeyEvent_IsCapsLockOn(input, &mut caps);
        (
            sys::OH_ArkUI_KeyEvent_GetType(input),
            sys::OH_ArkUI_KeyEvent_GetKeyCode(input),
        )
    };
    // SAFETY: the source of the same live event, on both down and up.
    let hardware_space = code == crate::typing::SPACE
        && unsafe { sys::OH_ArkUI_KeyEvent_GetKeySource(input) }
            == sys::ARKUI_KEY_SOURCE_TYPE_KEYBOARD;
    let repeat = kind == sys::ARKUI_KEY_EVENT_LONG_PRESS;
    // A remote's OK waits for its release where holding it opens a context menu.
    if kind == sys::ARKUI_KEY_EVENT_UP {
        if code != crate::typing::SPACE || hardware_space {
            crate::ime::key_up(page, code);
        }
        if code == 2016 && host.key(Key::ConfirmUp, false, false) {
            // SAFETY: as above.
            unsafe { sys::OH_ArkUI_KeyEvent_SetConsumed(input, true) };
        }
        return;
    }
    if kind != sys::ARKUI_KEY_EVENT_DOWN && !repeat {
        return;
    }
    let shift = modifiers & sys::ARKUI_MODIFIER_KEY_SHIFT != 0;
    let ctrl = modifiers & sys::ARKUI_MODIFIER_KEY_CTRL != 0;
    let alt = modifiers & sys::ARKUI_MODIFIER_KEY_ALT != 0;
    // A Ctrl chord: an editor's `keys` or a page key command may take it.
    let chord = (ctrl && !alt).then(|| chord_key(code, shift)).flatten();
    let caret = caret_key(code).filter(|_| !alt);
    let view_key = chord.or_else(|| crate::typing::view_key(code, shift, caps));
    if view_key.is_none() && caret.is_none() {
        return;
    }
    // Ctrl+Home and Ctrl+End reach a grid's ends; the arrow and Enter chords are the page's.
    let view_key = view_key.map(|key| match (key, ctrl, shift, alt) {
        (Key::Home, true, ..) => Key::ModHome,
        (Key::End, true, ..) => Key::ModEnd,
        (Key::Up, true, true, false) => Key::ModShiftUp,
        (Key::Down, true, true, false) => Key::ModShiftDown,
        (Key::Up, false, false, true) => Key::AltUp,
        (Key::Down, false, false, true) => Key::AltDown,
        (Key::Activate, true, false, false) => Key::ModEnter,
        (Key::Activate, true, true, false) => Key::ModShiftEnter,
        (key, ..) => key,
    });
    let offered = view_key.and_then(|key| match key {
        Key::Tab if ctrl || alt => None,
        Key::Tab if shift => Some(Key::ShiftTab),
        Key::Activate if shift && !ctrl && !alt => Some(Key::ShiftEnter),
        Key::Activate => None,
        Key::Confirm => Some(Key::Activate),
        Key::Mod(_)
        | Key::ModShift(_)
        | Key::ModShiftUp
        | Key::ModShiftDown
        | Key::AltUp
        | Key::AltDown
        | Key::ModEnter
        | Key::ModShiftEnter => Some(key),
        _ if shift || ctrl || alt => None,
        key => Some(key),
    });
    let press = crate::typing::Press {
        key: view_key,
        offered,
        caret,
        shift,
        ctrl,
        alt,
        repeat,
        space_meta: if hardware_space {
            space_meta(input)
        } else {
            None
        },
    };
    if crate::ime::press(page, code, press) {
        // SAFETY: as above.
        unsafe { sys::OH_ArkUI_KeyEvent_SetConsumed(input, true) };
    }
}

fn caret_key(code: i32) -> Option<CaretKey> {
    Some(match code {
        2012 => CaretKey::Up,
        2013 => CaretKey::Down,
        2014 => CaretKey::Left,
        2015 => CaretKey::Right,
        2081 => CaretKey::Home,
        2082 => CaretKey::End,
        2055 => CaretKey::Backspace,
        2071 => CaretKey::Delete,
        _ => return None,
    })
}

/// A Ctrl chord's key by its ArkUI code (digits, letters, `/`, `,`, `.`), as the core names it.
fn chord_key(code: i32, shift: bool) -> Option<Key> {
    let key = match code {
        2000..=2009 => char::from(b'0' + (code - 2000) as u8),
        2017..=2042 => char::from(b'A' + (code - 2017) as u8),
        2043 => ',',
        2044 => '.',
        2064 => '/',
        _ => return None,
    };
    Some(if shift {
        Key::ModShift(key)
    } else {
        Key::Mod(key)
    })
}

/// The clock vsync timestamps and input event times use.
pub(crate) fn monotonic_ns() -> i64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a live out-pointer.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    now.tv_sec * 1_000_000_000 + now.tv_nsec
}

/// ArkUI modifier keys as the core's: ArkUI reports no meta key.
fn modifiers(input: *const sys::ArkUI_UIInputEvent) -> Modifiers {
    let mut keys = 0u64;
    // SAFETY: the live input event of this callback and a live out-pointer.
    unsafe { sys::OH_ArkUI_UIInputEvent_GetModifierKeyStates(input, &mut keys) };
    Modifiers {
        shift: keys & sys::ARKUI_MODIFIER_KEY_SHIFT != 0,
        alt: keys & sys::ARKUI_MODIFIER_KEY_ALT != 0,
        meta: false,
        ctrl: keys & sys::ARKUI_MODIFIER_KEY_CTRL != 0,
    }
}

/// Every pointer of a touch event goes to the core with its id; the core decides what a
/// second finger means.
fn touch(host: &pages::Host, input: *mut sys::ArkUI_UIInputEvent) {
    let adapter = host.adapter();
    let scale = adapter.placement().0;
    // SAFETY: the live input event of this callback; indices below the reported counts.
    let (action, time, tool, points, changed) = unsafe {
        let points: Vec<(i32, f32, f32, f32)> =
            (0..sys::OH_ArkUI_PointerEvent_GetPointerCount(input))
                .map(|i| {
                    (
                        sys::OH_ArkUI_PointerEvent_GetPointerId(input, i),
                        // Node events report virtual pixels; the host works in device pixels.
                        sys::OH_ArkUI_PointerEvent_GetXByIndex(input, i) * scale,
                        sys::OH_ArkUI_PointerEvent_GetYByIndex(input, i) * scale,
                        sys::OH_ArkUI_PointerEvent_GetPressure(input, i),
                    )
                })
                .collect();
        let mut raw = 0u32;
        let changed = (sys::OH_ArkUI_PointerEvent_GetChangedPointerId(input, &mut raw) == 0)
            .then_some(raw as i32)
            .filter(|id| points.iter().any(|p| p.0 == *id));
        (
            sys::OH_ArkUI_UIInputEvent_GetAction(input),
            sys::OH_ArkUI_UIInputEvent_GetEventTime(input),
            sys::OH_ArkUI_UIInputEvent_GetToolType(input),
            points,
            changed,
        )
    };
    if tool == sys::UI_INPUT_EVENT_TOOL_TYPE_MOUSE && adapter.mouse().middle() {
        return;
    }
    let kind = match tool {
        sys::UI_INPUT_EVENT_TOOL_TYPE_PEN => PointerKind::Pen,
        sys::UI_INPUT_EVENT_TOOL_TYPE_MOUSE | sys::UI_INPUT_EVENT_TOOL_TYPE_TOUCHPAD => {
            PointerKind::Mouse
        }
        _ => PointerKind::Touch,
    };
    let modifiers = modifiers(input);
    if action == sys::UI_TOUCH_EVENT_ACTION_DOWN && adapter.pointers().is_empty() {
        adapter.begin_gesture();
        // A finger on a device that also has a mouse leaves no hover behind.
        if tool == sys::UI_INPUT_EVENT_TOOL_TYPE_FINGER {
            host.hover(None);
        }
    }
    let mut events = Vec::new();
    {
        let mut table = adapter.pointers();
        // Without the changed-pointer call: a down is the id not yet tracked.
        let changed = changed.or_else(|| match action {
            sys::UI_TOUCH_EVENT_ACTION_DOWN => points
                .iter()
                .find(|p| table.iter().all(|t| t.id != p.0))
                .map(|p| p.0),
            _ => points.first().map(|p| p.0),
        });
        // Event times are monotonic nanoseconds, the clock the adapter's own `now` runs on.
        let (now, monotonic) = (adapter.now(), monotonic_ns());
        let pointer = |phase: PointerPhase,
                       (id, x, y, pressure): (i32, f32, f32, f32),
                       kind: PointerKind,
                       velocity: [f32; 2],
                       at: i64| Pointer {
            phase,
            button: Default::default(),
            id: id as u32 as u64,
            kind,
            x,
            y,
            pressure: (kind == PointerKind::Pen).then(|| pressure.clamp(0.0, 1.0)),
            modifiers,
            slop: SLOP_VP * scale,
            velocity,
            min_fling: MIN_FLING_VP * scale,
            time: (at > 0).then(|| {
                now.saturating_sub(std::time::Duration::from_nanos(
                    u64::try_from(monotonic - at).unwrap_or(0),
                ))
            }),
        };
        // Batched samples feed the velocity and, on a move, reach the core as moves of their own.
        let mut history = Vec::new();
        for tracked in table.iter_mut() {
            for (at, x, y, pressure) in samples(input, tracked.id, scale) {
                tracked.velocity.add(at, x, y);
                if action == sys::UI_TOUCH_EVENT_ACTION_MOVE {
                    let sample = (tracked.id, x, y, pressure);
                    let event = pointer(PointerPhase::Move, sample, tracked.kind, [0.0; 2], at);
                    history.push((at, event));
                }
            }
        }
        history.sort_by_key(|(at, _)| *at);
        events.extend(history.into_iter().map(|(_, event)| event));
        match action {
            sys::UI_TOUCH_EVENT_ACTION_DOWN => {
                if let Some(point) = changed
                    .and_then(|id| points.iter().find(|p| p.0 == id))
                    .filter(|p| table.iter().all(|t| t.id != p.0))
                {
                    let mut velocity = Velocity::default();
                    velocity.add(time, point.1, point.2);
                    table.push(Tracked {
                        id: point.0,
                        kind,
                        velocity,
                    });
                    events.push(pointer(PointerPhase::Down, *point, kind, [0.0; 2], time));
                }
            }
            sys::UI_TOUCH_EVENT_ACTION_MOVE => {
                for tracked in table.iter_mut() {
                    if let Some(point) = points.iter().find(|p| p.0 == tracked.id) {
                        tracked.velocity.add(time, point.1, point.2);
                        events.push(pointer(
                            PointerPhase::Move,
                            *point,
                            tracked.kind,
                            [0.0; 2],
                            time,
                        ));
                    }
                }
            }
            sys::UI_TOUCH_EVENT_ACTION_UP => {
                if let Some(index) = changed.and_then(|id| table.iter().position(|t| t.id == id))
                    && let Some(point) = points.iter().find(|p| p.0 == table[index].id)
                {
                    let mut tracked = table.remove(index);
                    tracked.velocity.add(time, point.1, point.2);
                    let velocity = tracked.velocity.estimate();
                    events.push(pointer(
                        PointerPhase::Up,
                        *point,
                        tracked.kind,
                        velocity,
                        time,
                    ));
                }
            }
            _ => {
                for tracked in table.drain(..) {
                    let point = points
                        .iter()
                        .find(|p| p.0 == tracked.id)
                        .copied()
                        .unwrap_or((tracked.id, 0.0, 0.0, 0.0));
                    events.push(pointer(
                        PointerPhase::Cancel,
                        point,
                        tracked.kind,
                        [0.0; 2],
                        time,
                    ));
                }
            }
        }
    }
    host.input_age(u64::try_from((monotonic_ns() - time) / 1000).unwrap_or(0));
    let mut consumed = false;
    for event in events {
        consumed |= host.pointer(event);
    }
    if consumed && adapter.claimed() {
        // SAFETY: the live input event of this callback.
        unsafe { sys::OH_ArkUI_PointerEvent_SetStopPropagation(input, true) };
    }
}

/// An ancestor took this page's touches over (a sheet drag): each tracked pointer ends
/// as a cancel, and the rest of the sequence finds none to move.
pub(crate) fn cancel_touches(host: &pages::Host) {
    let adapter = host.adapter();
    let cancelled: Vec<Pointer> = adapter
        .pointers()
        .drain(..)
        .map(|tracked| Pointer {
            phase: PointerPhase::Cancel,
            id: tracked.id as u32 as u64,
            kind: tracked.kind,
            ..Pointer::default()
        })
        .collect();
    for event in cancelled {
        host.pointer(event);
    }
}

/// Pointer `id`'s batched samples, oldest first, as `(time, x, y, pressure)`; a history entry
/// lists its pointers in its own order, so they are found by id.
fn samples(
    input: *const sys::ArkUI_UIInputEvent,
    id: i32,
    scale: f32,
) -> Vec<(i64, f32, f32, f32)> {
    let mut out = Vec::new();
    // SAFETY: the live input event of this callback; indices below the reported counts.
    unsafe {
        for h in 0..sys::OH_ArkUI_PointerEvent_GetHistorySize(input) {
            for i in 0..sys::OH_ArkUI_PointerEvent_GetHistoryPointerCount(input, h) {
                if sys::OH_ArkUI_PointerEvent_GetHistoryPointerId(input, i, h) == id {
                    out.push((
                        sys::OH_ArkUI_PointerEvent_GetHistoryEventTime(input, h),
                        sys::OH_ArkUI_PointerEvent_GetHistoryX(input, i, h) * scale,
                        sys::OH_ArkUI_PointerEvent_GetHistoryY(input, i, h) * scale,
                        sys::OH_ArkUI_PointerEvent_GetHistoryPressure(input, i, h),
                    ));
                }
            }
        }
    }
    out
}

/// One wheel notch in degrees, as ArkUI reports a mouse wheel.
const NOTCH_DEGREES: f64 = 15.0;

/// A mouse wheel or touchpad scroll goes to `wheel`, a touchpad pinch to `magnify`; what the
/// page leaves passes on to the node's ancestors.
fn axis(host: &pages::Host, input: *mut sys::ArkUI_UIInputEvent) {
    let adapter = host.adapter();
    let scale = adapter.placement().0;
    // SAFETY: the live axis event of this callback.
    let (action, tool, x, y, vertical, horizontal, pinch) = unsafe {
        (
            sys::OH_ArkUI_AxisEvent_GetAxisAction(input),
            sys::OH_ArkUI_UIInputEvent_GetToolType(input),
            sys::OH_ArkUI_PointerEvent_GetX(input) * scale,
            sys::OH_ArkUI_PointerEvent_GetY(input) * scale,
            sys::OH_ArkUI_AxisEvent_GetVerticalAxisValue(input),
            sys::OH_ArkUI_AxisEvent_GetHorizontalAxisValue(input),
            sys::OH_ArkUI_AxisEvent_GetPinchAxisScaleValue(input),
        )
    };
    let phase = match action {
        sys::UI_AXIS_EVENT_ACTION_BEGIN => WheelPhase::Began,
        sys::UI_AXIS_EVENT_ACTION_UPDATE => WheelPhase::Changed,
        sys::UI_AXIS_EVENT_ACTION_END | sys::UI_AXIS_EVENT_ACTION_CANCEL => WheelPhase::Ended,
        _ => WheelPhase::Discrete,
    };
    let handled = {
        let mut last = adapter.pinch();
        // The pinch axis is cumulative from 1 at its begin; the core takes the factor per event.
        if pinch > 0.0 || (*last > 0.0 && phase == WheelPhase::Ended) {
            let (factor, phase) = match phase {
                WheelPhase::Began => (pinch, WheelPhase::Began),
                WheelPhase::Ended => (1.0, WheelPhase::Ended),
                _ => (
                    if *last > 0.0 { pinch / *last } else { 1.0 },
                    WheelPhase::Changed,
                ),
            };
            *last = if phase == WheelPhase::Ended {
                0.0
            } else {
                pinch
            };
            drop(last);
            host.magnify(Magnify {
                x,
                y,
                scale: factor as f32,
                phase,
            })
        } else {
            drop(last);
            let modifiers = modifiers(input);
            // A wheel reports degrees, positive rolled away from the user; a touchpad reports
            // pixels, positive toward the start once natural scrolling is applied, as the core takes.
            let (dx, dy, precise, phase) = if tool == sys::UI_INPUT_EVENT_TOOL_TYPE_MOUSE {
                (
                    -horizontal / NOTCH_DEGREES,
                    vertical / NOTCH_DEGREES,
                    false,
                    WheelPhase::Discrete,
                )
            } else {
                (horizontal, vertical, true, phase)
            };
            if !precise && dx == 0.0 && dy == 0.0 {
                return;
            }
            host.wheel(Wheel {
                x,
                y,
                dx: dx as f32,
                dy: dy as f32,
                precise,
                phase,
                modifiers,
                touchpad_pinch: false,
            })
        }
    };
    if !handled {
        // SAFETY: the live axis event of this callback.
        unsafe { sys::OH_ArkUI_AxisEvent_SetPropagation(input, true) };
    }
}
