use std::sync::OnceLock;

use async_trait::async_trait;
use jni::objects::{Global, JClass, JObject, JString, JValue};
use jni::{jni_sig, jni_str};
use serde_json::{Value, json};

use super::{Platform, with_env};
use crate::traits::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureDelivery,
    GestureEnd, GestureInput, GesturePoint, GestureShape, GestureTarget, InputReceiver,
    NativeGesture, PullRefreshIndicator, Receiver, WHEEL_NOTCH, WindowFrame, tap_as_presses,
};
use crate::traits::mouse::AppMouseButton;
use lingxia_error::Error;

const CLASS: &str = "com.lingxia.lxapp.APIs.LxAppGesture";
/// A pinch or wheel resolves after the page heard its end; the core ends a wheel gesture
/// 150 ms after its last event.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(200);

/// Loaded through the SDK's class loader: JNI threads started from Rust
/// resolve `FindClass` against the system loader, which has no app classes.
fn gesture_class(env: &mut jni::Env) -> Result<&'static Global<JClass<'static>>, Error> {
    static CLASS_REF: OnceLock<Global<JClass<'static>>> = OnceLock::new();
    if let Some(class) = CLASS_REF.get() {
        return Ok(class);
    }
    let anchor: &JClass = super::get_cached_class(super::CachedClass::Lingxia)
        .map_err(|e| Error::internal(e.to_string()))?;
    let loader = env
        .call_method(
            anchor,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?
        .l()?;
    let name = env.new_string(CLASS)?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?
        .l()?;
    let class = env.cast_local::<JClass>(class)?;
    let global = env.new_global_ref(class)?;
    Ok(CLASS_REF.get_or_init(|| global))
}

fn call(method: &'static str, args: [&str; 3], arity3: bool) -> Result<Value, Error> {
    with_env(|env| -> Result<Value, Error> {
        let class = gesture_class(env)?;
        let a = env.new_string(args[0])?;
        let b = env.new_string(args[1])?;
        let result = if arity3 {
            let c = env.new_string(args[2])?;
            env.call_static_method(
                class,
                jni::strings::JNIString::new(method),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"
                ),
                &[JValue::Object(&a), JValue::Object(&b), JValue::Object(&c)],
            )
        } else {
            env.call_static_method(
                class,
                jni::strings::JNIString::new(method),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&a), JValue::Object(&b)],
            )
        };
        if env.exception_check() {
            env.exception_clear();
            return Err(Error::internal(format!("{CLASS}.{method} threw")));
        }
        let obj: JObject = result?.l()?;
        if obj.is_null() {
            return Err(Error::internal(format!("{CLASS}.{method} returned null")));
        }
        let text = unsafe { JString::from_raw(env, obj.into_raw() as _) }
            .try_to_string(env)
            .map_err(|e| Error::internal(e.to_string()))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| Error::internal(format!("{CLASS}.{method}: {e}")))?;
        match value["error"].as_str() {
            Some(error) => Err(Error::internal(error.to_owned())),
            None => Ok(value),
        }
    })
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Error::internal(format!("gesture worker: {e}")))?
}

fn perform(request: AppGestureRequest) -> Result<AppGestureResult, Error> {
    let (app_id, webtag) = match &request.target {
        GestureTarget::Page { app_id, webtag, .. } => (app_id.clone(), webtag.clone()),
        // Window gestures land in the presenting activity, whatever lxapp it shows.
        GestureTarget::Window { .. } => (String::new(), String::new()),
    };
    if let GestureShape::Wheel {
        at, ctrl, phased, ..
    } = &request.shape
    {
        return wheel(&request, &app_id, &webtag, *at, *ctrl, *phased);
    }
    if request.button == AppMouseButton::Middle {
        let body = middle_drag(&request)?;
        let reply = call("perform", [&app_id, &webtag, &body.to_string()], true)?;
        return Ok(result(GestureInput::Mouse, &reply));
    }
    if request.button != AppMouseButton::Left
        || request
            .input
            .is_some_and(|input| input != GestureInput::Touch)
    {
        return Err(Error::not_supported(format!(
            "unsupported Android gesture input {:?} with {:?}",
            request.input, request.button
        )));
    }
    let end = match request.end {
        GestureEnd::Up => "up",
        GestureEnd::Cancel => "cancel",
        GestureEnd::Hold => "hold",
    };
    let track =
        |path: &[GesturePoint]| path.iter().map(|p| [p.x, p.y, p.at_ms]).collect::<Vec<_>>();
    let body = if matches!(request.shape, GestureShape::Pinch { .. }) {
        if request.finger.is_some() || request.end == GestureEnd::Hold {
            return Err(Error::invalid_arg(
                "a pinch puts down and lifts its own two fingers; hold single fingers for the raw form",
            ));
        }
        let [a, b] = request.shape.pinch_paths().map_err(Error::invalid_arg)?;
        json!({ "paths": [track(&a), track(&b)], "end": end })
    } else {
        let points = request.shape.points().map_err(Error::invalid_arg)?;
        json!({
            "points": track(&points),
            "end": end,
            "finger": request.finger.unwrap_or(0),
        })
    };
    let reply = call("perform", [&app_id, &webtag, &body.to_string()], true)?;
    if matches!(request.shape, GestureShape::Pinch { .. }) {
        std::thread::sleep(SETTLE);
    }
    Ok(result(GestureInput::Touch, &reply))
}

fn middle_drag(request: &AppGestureRequest) -> Result<Value, Error> {
    if !matches!(request.shape, GestureShape::Line { .. })
        || request.end != GestureEnd::Up
        || request.finger.is_some()
        || request.input != Some(GestureInput::Mouse)
    {
        return Err(Error::not_supported(
            "a middle drag needs a complete mouse path",
        ));
    }
    let points = request.shape.points().map_err(Error::invalid_arg)?;
    let path = points
        .iter()
        .map(|p| [p.x, p.y, p.at_ms])
        .collect::<Vec<_>>();
    Ok(json!({ "points": path, "middle": true }))
}

/// Mouse-wheel notches through the window, as `ACTION_SCROLL`; Android has no phased scroll.
fn wheel(
    request: &AppGestureRequest,
    app_id: &str,
    webtag: &str,
    at: [f64; 2],
    ctrl: bool,
    phased: bool,
) -> Result<AppGestureResult, Error> {
    if phased
        || request
            .input
            .is_some_and(|input| input != GestureInput::Mouse)
    {
        return Err(Error::not_supported(
            "Android delivers a wheel as mouse notches only; a phased trackpad scroll is not available",
        ));
    }
    if request.finger.is_some() {
        return Err(Error::invalid_arg("a wheel has no finger to continue"));
    }
    // `AXIS_VSCROLL` is positive scrolling up and `AXIS_HSCROLL` positive scrolling right.
    let steps = request
        .shape
        .wheel_steps()
        .map_err(Error::invalid_arg)?
        .into_iter()
        .map(|[dx, dy]| [dx / WHEEL_NOTCH, -dy / WHEEL_NOTCH])
        .collect::<Vec<_>>();
    let body = json!({ "at": at, "steps": steps, "ctrl": ctrl }).to_string();
    let reply = call("wheel", [app_id, webtag, &body], true)?;
    std::thread::sleep(SETTLE);
    Ok(result(GestureInput::Mouse, &reply))
}

/// The presented lxapp and page a target names; empty for the window.
fn target_ids(target: GestureTarget) -> (String, String) {
    match target {
        GestureTarget::Page { app_id, webtag, .. } => (app_id, webtag),
        GestureTarget::Window { .. } => (String::new(), String::new()),
    }
}

fn result(input: GestureInput, reply: &Value) -> AppGestureResult {
    AppGestureResult {
        input,
        delivered: match reply["delivered"].as_str() {
            Some("window") => GestureDelivery::Window,
            _ => GestureDelivery::View,
        },
        events: reply["events"].as_u64().unwrap_or(0) as u32,
        duration_ms: reply["durationMs"].as_f64().unwrap_or(0.0),
        finger: reply["finger"].as_u64(),
    }
}

#[async_trait]
impl NativeGesture for Platform {
    fn gesture_inputs(&self) -> Vec<GestureInput> {
        vec![GestureInput::Touch, GestureInput::Mouse]
    }

    fn host_capabilities(&self) -> Vec<crate::traits::gesture::HostCapability> {
        use crate::traits::gesture::HostCapability;
        vec![
            HostCapability::Chrome,
            HostCapability::RefreshIndicator,
            HostCapability::HostInput,
        ]
    }

    async fn perform_app_gesture(
        &self,
        request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error> {
        if matches!(request.shape, GestureShape::Tap { .. }) {
            return tap_as_presses(request, |press| blocking(move || perform(press))).await;
        }
        blocking(move || perform(request)).await
    }

    async fn gesture_viewport(&self, target: GestureTarget) -> Result<[f64; 4], Error> {
        let (app_id, webtag) = target_ids(target);
        let reply = blocking(move || call("viewport", [&app_id, &webtag, ""], false)).await?;
        let field = |name: &str| reply[name].as_f64().unwrap_or(0.0);
        Ok([field("left"), field("top"), field("width"), field("height")])
    }

    async fn chrome_elements(&self, scope: Option<String>) -> Result<Vec<ChromeElement>, Error> {
        let scope = scope.unwrap_or_default();
        let reply = blocking(move || call("chrome", ["", &scope, ""], false)).await?;
        serde_json::from_value(reply["elements"].clone())
            .map_err(|e| Error::internal(format!("chrome elements: {e}")))
    }

    async fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        let (app_id, webtag) = (app_id.to_owned(), webtag.to_owned());
        let reply =
            blocking(move || call("pullRefreshState", [&app_id, &webtag, ""], false)).await?;
        Ok(reply["phase"].as_str().map(|phase| PullRefreshIndicator {
            phase: phase.to_owned(),
            offset: reply["offset"].as_f64().unwrap_or(0.0),
        }))
    }

    async fn perform_edge_back(
        &self,
        window_id: Option<String>,
        edge: FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        let _ = (window_id, edge);
        Err(Error::not_supported(
            "edge back is a system gesture on Android; an app cannot inject into System UI",
        ))
    }

    fn webview_page_gestures(&self) -> bool {
        true
    }

    // Page CSS pixels are dp, as window points are: only the origin differs.
    async fn gesture_window_frame(&self, target: GestureTarget) -> Result<WindowFrame, Error> {
        let (app_id, webtag) = target_ids(target);
        let reply = blocking(move || call("windowFrame", [&app_id, &webtag, ""], false)).await?;
        Ok(WindowFrame {
            window_id: "main".to_string(),
            origin: [
                reply["x"].as_f64().unwrap_or(0.0),
                reply["y"].as_f64().unwrap_or(0.0),
            ],
            scale: [1.0, 1.0],
        })
    }

    async fn input_receiver(
        &self,
        target: GestureTarget,
        at: [f64; 2],
    ) -> Result<InputReceiver, Error> {
        let (app_id, webtag) = target_ids(target);
        let request = json!({ "x": at[0], "y": at[1] }).to_string();
        // Focus leaves the activity briefly around an accessibility action or a closing
        // sheet; only a window still holding it after a moment takes the touch.
        let mut reply = Value::Null;
        for attempt in 0..4 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
            let (app_id, webtag, request) = (app_id.clone(), webtag.clone(), request.clone());
            reply = blocking(move || call("receiver", [&app_id, &webtag, &request], true)).await?;
            if reply["receiver"]["kind"] != "system" {
                break;
            }
        }
        let point = |name: &str| -> Option<[f64; 2]> {
            let p = reply[name].as_array()?;
            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
        };
        let mut receiver = reply["receiver"].clone();
        // An empty instance id is a GPU view of no page, which no locator addresses.
        if receiver["kind"] == "page" && receiver["page_instance_id"].as_str() == Some("") {
            receiver = json!({ "kind": "other", "label": "a GPU view of no page" });
        }
        let receiver = if receiver["kind"] == "webview" {
            Receiver::web_view(receiver["webtag"].as_str().unwrap_or_default())
        } else {
            serde_json::from_value(receiver)
                .map_err(|e| Error::internal(format!("receiver: {e}")))?
        };
        Ok(InputReceiver {
            window_point: point("windowPoint")
                .ok_or_else(|| Error::internal("receiver: no window point"))?,
            receiver,
            local_point: point("localPoint"),
        })
    }

    // A phone turns with the device: rotate it through the device fixture.
    async fn orient_window(&self, _landscape: bool) -> Result<[f64; 2], Error> {
        Err(Error::not_supported(
            "window orientation on Android".to_string(),
        ))
    }
}

#[test]
fn middle_drag_keeps_its_times_and_never_continues_a_finger() {
    let mut request: AppGestureRequest = serde_json::from_value(json!({
        "target":{"kind":"window"}, "button":"middle", "input":"mouse",
        "shape":{"kind":"line","from":[1,2],"to":[9,8],"duration_ms":50,"steps":2}
    }))
    .unwrap();
    let body = middle_drag(&request).unwrap();
    assert_eq!(body["middle"], true);
    assert_eq!(
        body["points"],
        json!([[1.0, 2.0, 0.0], [5.0, 5.0, 25.0], [9.0, 8.0, 50.0]])
    );
    request.finger = Some(1);
    assert_eq!(
        middle_drag(&request).unwrap_err().code(),
        lingxia_error::code::NOT_SUPPORTED
    );
}
