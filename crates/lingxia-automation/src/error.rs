//! Stable JS error codes for automation driver failures.
//!
//! The shared lower half (`lxapp::automation`) reports failures as plain
//! strings. Each failure a test can act on gets its own `code` — the contract
//! clients match on; the message is for people — and a page failure carries
//! `data` naming the page it concerned. A failure the framework already has a
//! code for takes that code, with a registered `reason` when the code alone
//! does not say what failed; one nothing classifies is `E_INTERNAL`.

use lxapp::{LxApp, automation as auto};
use rong::{HostError, RongJSError, error::ErrorData};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A driver failure nothing more specific describes: the driver itself went wrong.
pub(crate) const E_INTERNAL: &str = lingxia_error::code::INTERNAL;
/// The call's arguments are wrong.
pub(crate) const E_INVALID_ARG: &str = lingxia_error::code::INVALID_ARG;
/// The calling context lacks the automation privilege the call needs.
pub(crate) const E_AUTOMATION_PRIVILEGE: &str = "E_AUTOMATION_PRIVILEGE";
/// The target page is not the active instance (not open, or replaced).
pub(crate) const E_PAGE_NOT_ACTIVE: &str = "E_PAGE_NOT_ACTIVE";
/// The page exists but has no WebView/current page to act on yet.
pub(crate) const E_PAGE_NOT_READY: &str = "E_PAGE_NOT_READY";
/// A GPU page failed before presenting a frame; the message carries its error.
pub(crate) const E_PAGE_FAILED: &str = "E_PAGE_FAILED";
/// A GPU page cannot answer the selector form; the message lists the forms it can.
pub(crate) const E_SELECTOR_UNSUPPORTED: &str = "E_SELECTOR_UNSUPPORTED";
/// The page cannot do this (a GPU page without the operation, a key it has no meaning for).
pub(crate) const E_NOT_SUPPORTED: &str = lingxia_error::code::NOT_SUPPORTED;
/// No element matched the selector at dispatch; reason [`ELEMENT_NOT_FOUND`].
pub(crate) const E_NOT_FOUND: &str = lingxia_error::code::NOT_FOUND;
/// The element matched but cannot take the input (disabled, not editable, ...).
pub(crate) const E_ELEMENT_NOT_INTERACTABLE: &str = "E_ELEMENT_NOT_INTERACTABLE";
/// A GPU page dropped a queued act because its control or option went away
/// before it ran; nothing happened, so it can be resolved and sent again.
pub(crate) const E_ACT_DROPPED: &str = "E_ACT_DROPPED";
/// A driver wait ran out of time; reason [`AUTOMATION_WAIT_TIMED_OUT`].
pub(crate) const E_TIMEOUT: &str = lingxia_error::code::TIMEOUT;
/// The `reason` of an [`E_NOT_FOUND`] automation failure.
pub(crate) const ELEMENT_NOT_FOUND: &str = "elementNotFound";
/// The `reason` of an [`E_TIMEOUT`] automation failure: a driver or desktop wait ran out.
pub(crate) const AUTOMATION_WAIT_TIMED_OUT: &str = "automationWaitTimedOut";
/// The `reason` of an [`E_TIMEOUT`] evaluation that did not settle within its timeout.
pub(crate) const EVAL_TIMED_OUT: &str = "evalTimedOut";
/// The state a page is in: a `<webview>` has not drawn yet.
pub(crate) const E_INVALID_STATE: &str = lingxia_error::code::INVALID_STATE;
/// The `reason` of an [`E_INVALID_STATE`] capture: a `<webview>` has not drawn yet.
pub(crate) const WEBVIEW_NOT_READY: &str = "webviewNotReady";
/// How the GPU page starts the message of a capture a `<webview>` has not drawn for.
const WEBVIEW_NOT_DRAWN: &str = "webview not drawn:";
/// The `reason` of an `E_INVALID_ARG` desktop match that resolved to more than one target.
#[cfg(feature = "desktop")]
pub(crate) const AMBIGUOUS_TARGET: &str = "ambiguousTarget";
/// The `reason` of an [`E_NOT_FOUND`] desktop target whose handle expired, such as a window id.
pub(crate) const STALE_TARGET: &str = "staleTarget";
/// The `reason` of an [`E_NOT_FOUND`] page name the lxapp does not declare.
pub(crate) const PAGE_NOT_FOUND: &str = "pageNotFound";
/// The `reason` of an [`E_INVALID_STATE`] call that works only inside a live host test run.
pub(crate) const HOST_RUN_REQUIRED: &str = "hostRunRequired";
/// How a refusal outside a live host test run reads, the lower half's included.
const HOST_RUN_ONLY: [&str; 3] = [
    "only inside a host automation run",
    "run that owns this driver has ended",
    "this automation run has ended",
];

fn outside_run(message: &str) -> bool {
    HOST_RUN_ONLY.iter().any(|mark| message.contains(mark))
}
/// The `reason` of an [`E_INVALID_STATE`] desktop call whose backend, display or app is not there.
#[cfg(feature = "desktop")]
pub(crate) const DESKTOP_UNAVAILABLE: &str = "desktopUnavailable";
/// The evaluated script threw.
pub(crate) const E_EVAL_SCRIPT: &str = "E_EVAL_SCRIPT";
/// Profile rollback outside an isolated run, or for an app it does not isolate.
pub(crate) const E_PROFILE_NOT_ISOLATED: &str = "E_PROFILE_NOT_ISOLATED";
/// A test clock call needs an installed clock and none is (or a reopen dropped it).
#[cfg_attr(not(feature = "runtime"), allow(dead_code))]
pub(crate) const E_CLOCK_NOT_INSTALLED: &str = "E_CLOCK_NOT_INSTALLED";
/// `clock.install()` while a clock is already installed.
#[cfg_attr(not(feature = "runtime"), allow(dead_code))]
pub(crate) const E_CLOCK_INSTALLED: &str = "E_CLOCK_INSTALLED";

/// A page action rejected without a code of its own (or with one past the
/// intern bound); `data.cause` still carries what it rejected with.
pub(crate) const E_PAGE_ACTION: &str = "E_PAGE_ACTION";

/// A page action's own rejection code, kept verbatim so a spec sees what the
/// View's promise rejected with. Codes are a small, app-defined set; the
/// bound only stops a pathological app from growing it without limit.
pub(crate) fn page_action_code(code: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    const MAX_CODES: usize = 256;
    static CODES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let code = code.trim();
    if code.is_empty() || code.len() > 64 {
        return E_PAGE_ACTION;
    }
    let mut codes = CODES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(interned) = codes.get(code) {
        return interned;
    }
    if codes.len() >= MAX_CODES {
        return E_PAGE_ACTION;
    }
    let interned: &'static str = Box::leak(code.to_owned().into_boxed_str());
    codes.insert(interned);
    interned
}

/// The code for a driver or lower-half failure message.
pub(crate) fn code_for(message: &str) -> &'static str {
    if message.contains("_privilege_required:") {
        E_AUTOMATION_PRIVILEGE
    } else if message.starts_with(WEBVIEW_NOT_DRAWN) {
        E_INVALID_STATE
    } else if message.starts_with("page is not active:")
        || (message.starts_with("page instance ")
            && message.contains("was disposed before runtime became ready"))
    {
        E_PAGE_NOT_ACTIVE
    } else if message == "page WebView is not ready"
        || message.starts_with("E_PAGE_NOT_READY:")
        || message.to_ascii_lowercase().contains("webview not ready")
        || message.to_ascii_lowercase().contains("no current page")
    {
        E_PAGE_NOT_READY
    } else if message.starts_with("E_PAGE_FAILED:") {
        E_PAGE_FAILED
    } else if message.starts_with("E_SELECTOR_UNSUPPORTED:") {
        E_SELECTOR_UNSUPPORTED
    } else if message.starts_with("E_NOT_SUPPORTED:") {
        E_NOT_SUPPORTED
    } else if message.starts_with("Element not found:") {
        E_NOT_FOUND
    } else if message.starts_with("Element not interactable:") {
        E_ELEMENT_NOT_INTERACTABLE
    } else if message.starts_with("E_ACT_DROPPED:") {
        E_ACT_DROPPED
    } else if message.starts_with("E_TIMEOUT:")
        || (message.starts_with("timed out after ") && message.contains(" waiting for "))
        || message.starts_with("timeout:")
    {
        E_TIMEOUT
    } else if let Some(code) = framework_code(message) {
        code
    } else if outside_run(message) {
        E_INVALID_STATE
    } else if message.starts_with("unknown page name:")
        || message.starts_with("not_found:")
        || message.starts_with("stale_ref:")
        || message.starts_with("browser tab not found:")
        || message.starts_with("browser tab webview not found:")
    {
        E_NOT_FOUND
    } else if ["not_visible:", "disabled:", "covered:", "not_editable:"]
        .iter()
        .any(|kind| message.starts_with(kind))
    {
        E_ELEMENT_NOT_INTERACTABLE
    } else if message == "page name is required"
        || message.ends_with("cannot replace a page")
        || message.starts_with("usage:")
    {
        E_INVALID_ARG
    } else if message.starts_with("already at the root of")
        || message.starts_with("another lxapp (")
        || message == "no current lxapp"
    {
        E_INVALID_STATE
    } else if message.starts_with("page WebView failed before runtime became ready") {
        E_PAGE_FAILED
    } else if message.starts_with("WebView destroyed") {
        E_PAGE_NOT_ACTIVE
    } else if message.starts_with("unsupported:") {
        E_NOT_SUPPORTED
    } else if message.starts_with("permission:") {
        lingxia_error::code::PERMISSION_DENIED
    } else {
        E_INTERNAL
    }
}

/// The framework code a message leads with, as `lingxia_error::Error` displays one
/// (`"E_NOT_FOUND: … (reason)"`) and the lower half tags its own (`"E_QUOTA: …"`).
fn framework_code(message: &str) -> Option<&'static str> {
    let (code, _) = message.split_once(':')?;
    lingxia_error::code::ALL
        .iter()
        .copied()
        .find(|known| *known == code)
}

/// The registered `reason` a displayed `lingxia_error::Error` ends with, when it is one
/// `code` comes with.
fn carried_reason(code: &str, message: &str) -> Option<&'static str> {
    let reason = message.strip_suffix(')')?.rsplit_once(" (")?.1;
    lingxia_error::REASONS
        .iter()
        .find(|(known, with)| *known == reason && *with == code)
        .map(|(known, _)| *known)
}

/// [`code_for`] for an evaluation: a script that threw gets its own code, and a
/// WebView that gave up waiting is an [`E_TIMEOUT`] with [`EVAL_TIMED_OUT`].
pub(crate) fn eval_code_for(message: &str) -> &'static str {
    if message.starts_with("JavaScript error:") {
        E_EVAL_SCRIPT
    } else if is_eval_timeout(message) {
        E_TIMEOUT
    } else {
        code_for(message)
    }
}

/// Every evaluation timeout's message ends so, the WebView's own included.
fn is_eval_timeout(message: &str) -> bool {
    message == "JavaScript evaluation timed out" || message.ends_with("eval timed out")
}

/// A coded automation error. A framework code an automation failure shares with
/// other callers carries the reason that tells them apart.
pub(crate) fn coded(code: &'static str, message: impl Into<String>) -> HostError {
    let message = message.into();
    let reason = carried_reason(code, &message).or(match code {
        E_NOT_FOUND if message.starts_with("unknown page name:") => Some(PAGE_NOT_FOUND),
        E_NOT_FOUND if message.starts_with("stale_ref:") || message.starts_with("browser tab") => {
            Some(STALE_TARGET)
        }
        E_NOT_FOUND
            if message.starts_with("Element not found:") || message.starts_with("not_found:") =>
        {
            Some(ELEMENT_NOT_FOUND)
        }
        E_TIMEOUT if is_eval_timeout(&message) => Some(EVAL_TIMED_OUT),
        E_TIMEOUT => Some(AUTOMATION_WAIT_TIMED_OUT),
        E_INVALID_STATE if message.starts_with(WEBVIEW_NOT_DRAWN) => Some(WEBVIEW_NOT_READY),
        E_INVALID_STATE if outside_run(&message) => Some(HOST_RUN_REQUIRED),
        _ => None,
    });
    let foreground = FOREGROUND.load(std::sync::atomic::Ordering::Relaxed);
    let mut error = HostError::new(code, in_background(code, message, foreground));
    if code == E_TIMEOUT {
        error = error.with_name("TimeoutError");
    }
    match reason {
        Some(reason) => error.with_reason(reason),
        None => error,
    }
}

/// The call's arguments are wrong.
pub(crate) fn invalid_arg(message: impl Into<String>) -> RongJSError {
    coded(E_INVALID_ARG, message).into()
}

/// The call cannot run in the state the host, app or run is in.
pub(crate) fn invalid_state(message: impl Into<String>) -> RongJSError {
    coded(E_INVALID_STATE, message).into()
}

/// This host cannot do it: the feature is not built in or not there.
pub(crate) fn not_supported(message: impl Into<String>) -> RongJSError {
    coded(E_NOT_SUPPORTED, message).into()
}

/// The driver itself went wrong.
pub(crate) fn internal(message: impl Into<String>) -> RongJSError {
    coded(E_INTERNAL, message).into()
}

/// The call works only inside a live host test run (`lxdev test`).
pub(crate) fn outside_host_run(message: impl Into<String>) -> RongJSError {
    coded(E_INVALID_STATE, message)
        .with_reason(HOST_RUN_REQUIRED)
        .into()
}

static FOREGROUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The host's foreground state, from hosts whose OS stops a background app's pages.
pub fn set_app_foreground(foreground: bool) {
    FOREGROUND.store(foreground, std::sync::atomic::Ordering::Relaxed);
}

/// A wait that ran out while the app was in the background says so: its pages
/// could not get ready, and nothing else in the message names why.
fn in_background(code: &str, message: String, foreground: bool) -> String {
    let waited = code == E_TIMEOUT || code == E_PAGE_NOT_READY;
    if !waited || foreground {
        return message;
    }
    format!(
        "{message} (the app is in the background: screen locked or another app in front; \
         unlock the device or bring the app to the foreground)"
    )
}

/// Attach JSON diagnostic data to an error.
pub(crate) fn with_json_data(error: HostError, data: &Value) -> HostError {
    error.with_data(error_data(data))
}

fn error_data(value: &Value) -> ErrorData {
    match value {
        Value::Null => ErrorData::Null,
        Value::Bool(value) => ErrorData::Bool(*value),
        Value::Number(value) => match (value.as_i64(), value.as_u64()) {
            (Some(value), _) => ErrorData::from(value),
            (None, Some(value)) => ErrorData::from(value),
            _ => ErrorData::from(value.as_f64().unwrap_or_default()),
        },
        Value::String(value) => ErrorData::String(value.clone()),
        Value::Array(values) => ErrorData::Array(values.iter().map(error_data).collect()),
        Value::Object(values) => ErrorData::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), error_data(value)))
                .collect::<BTreeMap<_, _>>(),
        ),
    }
}

/// One page instance as error data names it.
pub(crate) struct PageRef {
    pub name: Option<String>,
    pub path: String,
    pub instance_id: String,
}

impl PageRef {
    fn resolve(app: &Arc<LxApp>, page: Option<&str>) -> Option<Self> {
        let (page, name) = auto::resolve_page(app, page).ok()?;
        Some(Self {
            name,
            path: page.path(),
            instance_id: page.instance_id_string(),
        })
    }
}

/// `{ page, instanceId?, current? }`: the page the call targeted (the
/// resolved instance when it still resolves, else what the caller asked
/// for) and the page that was current when it failed.
pub(crate) fn page_data(
    requested: Option<&str>,
    target: Option<&PageRef>,
    current: Option<&PageRef>,
) -> Value {
    let mut data = Map::new();
    let page = target
        .map(|target| target.name.clone().unwrap_or_else(|| target.path.clone()))
        .or_else(|| requested.map(str::to_string));
    if let Some(page) = page {
        data.insert("page".into(), Value::String(page));
    }
    if let Some(target) = target {
        data.insert(
            "instanceId".into(),
            Value::String(target.instance_id.clone()),
        );
    }
    if let Some(current) = current {
        data.insert(
            "current".into(),
            json!({
                "name": current.name,
                "path": current.path,
                "instanceId": current.instance_id,
            }),
        );
    }
    Value::Object(data)
}

/// A page-driver failure: its code, plus `{ page, instanceId?, current? }`
/// read at the moment it failed.
pub(crate) fn page_error(
    app: &Arc<LxApp>,
    requested: Option<&str>,
    code: &'static str,
    message: impl Into<String>,
) -> RongJSError {
    page_error_with(app, requested, code, message, Map::new())
}

/// [`page_error`] with extra `data` fields beside the page ones.
pub(crate) fn page_error_with(
    app: &Arc<LxApp>,
    requested: Option<&str>,
    code: &'static str,
    message: impl Into<String>,
    extra: Map<String, Value>,
) -> RongJSError {
    let requested = requested
        .map(str::trim)
        .filter(|page| !page.is_empty() && !page.eq_ignore_ascii_case("current"));
    let target = PageRef::resolve(app, requested);
    let current = PageRef::resolve(app, None);
    let mut data = page_data(requested, target.as_ref(), current.as_ref());
    if let Value::Object(fields) = &mut data {
        fields.extend(extra);
    }
    with_json_data(coded(code, message), &data).into()
}

/// A failure concerning one known page instance (for example one the app's
/// own navigation disposed while a call waited on it).
pub(crate) fn instance_error(
    app: &Arc<LxApp>,
    page: &lxapp::PageInstance,
    name: Option<&str>,
    code: &'static str,
    message: impl Into<String>,
) -> RongJSError {
    let target = PageRef {
        name: name.map(str::to_string),
        path: page.path(),
        instance_id: page.instance_id_string(),
    };
    let current = PageRef::resolve(app, None);
    with_json_data(
        coded(code, message),
        &page_data(None, Some(&target), current.as_ref()),
    )
    .into()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_timeout_in_the_background_names_it() {
        use super::{E_INTERNAL, E_TIMEOUT, in_background};
        let message = "timed out after 15000ms waiting for page 4f2a to become ready";
        assert_eq!(in_background(E_TIMEOUT, message.into(), true), message);
        let named = in_background(E_TIMEOUT, message.into(), false);
        assert!(
            named.starts_with(message) && named.contains("in the background"),
            "{named}"
        );
        assert_eq!(in_background(E_INTERNAL, "boom".into(), false), "boom");
    }

    use super::*;

    #[test]
    fn page_action_codes_pass_through_verbatim() {
        assert_eq!(page_action_code("BRIDGE_NOT_READY"), "BRIDGE_NOT_READY");
        assert_eq!(page_action_code("3000"), "3000");
        assert!(std::ptr::eq(
            page_action_code("E_QUOTA"),
            page_action_code("E_QUOTA")
        ));
        assert_eq!(page_action_code(""), E_PAGE_ACTION);
        assert_eq!(page_action_code(&"X".repeat(65)), E_PAGE_ACTION);
    }

    #[test]
    fn lower_half_messages_map_to_stable_codes() {
        let cases = [
            (
                "automation_privilege_required: requires a host privilege grant and a sealed native grant",
                E_AUTOMATION_PRIVILEGE,
            ),
            (
                "host_privilege_required: requires a host privilege grant and a sealed native grant",
                E_AUTOMATION_PRIVILEGE,
            ),
            ("page is not active: detail", E_PAGE_NOT_ACTIVE),
            (
                "page instance 4f2a (pages/detail/index) was disposed before runtime became ready; current page is pages/home/index",
                E_PAGE_NOT_ACTIVE,
            ),
            ("page WebView is not ready", E_PAGE_NOT_READY),
            ("WebView error: No current page", E_PAGE_NOT_READY),
            ("no current page", E_PAGE_NOT_READY),
            ("E_PAGE_NOT_READY: no presented frame", E_PAGE_NOT_READY),
            (
                "E_PAGE_FAILED: the page failed before its first frame: VIEW_KEY: duplicate sibling",
                E_PAGE_FAILED,
            ),
            (
                "E_SELECTOR_UNSUPPORTED: `.card` on a GPU page",
                E_SELECTOR_UNSUPPORTED,
            ),
            (
                "E_NOT_SUPPORTED: frame counters are for GPU pages",
                E_NOT_SUPPORTED,
            ),
            ("Element not found: #save", E_NOT_FOUND),
            (
                "Element not interactable: not enabled",
                E_ELEMENT_NOT_INTERACTABLE,
            ),
            (
                "E_ACT_DROPPED: [data-testid=\"plan\"] option \"yearly\" is gone",
                E_ACT_DROPPED,
            ),
            ("E_TIMEOUT: waitFor '#save' (visible)", E_TIMEOUT),
            (
                "timed out after 15000ms waiting for page 4f2a to become ready",
                E_TIMEOUT,
            ),
            (
                "unknown page name: nope (this session knows: home)",
                E_NOT_FOUND,
            ),
            ("JavaScript error: boom", E_INTERNAL),
            ("a tab page cannot replace a page", E_INVALID_ARG),
            (
                "E_INVALID_ARG: frames must be a positive integer",
                E_INVALID_ARG,
            ),
            ("E_QUOTA: over quota", lingxia_error::code::QUOTA),
            ("already at the root of the home lxapp", E_INVALID_STATE),
            ("stale_ref: @e3 is gone", E_NOT_FOUND),
            ("covered: <div> is on top", E_ELEMENT_NOT_INTERACTABLE),
            ("page dblclick: unexpected answer 3", E_INTERNAL),
            (
                "webview not drawn: <webview> web has not drawn its content yet",
                E_INVALID_STATE,
            ),
        ];
        for (message, code) in cases {
            assert_eq!(code_for(message), code, "{message}");
        }
    }

    #[test]
    fn evaluations_separate_a_throwing_script_from_a_timeout() {
        assert_eq!(
            eval_code_for("JavaScript error: ReferenceError: x"),
            E_EVAL_SCRIPT
        );
        assert_eq!(eval_code_for("JavaScript evaluation timed out"), E_TIMEOUT);
        assert_eq!(eval_code_for("page eval timed out"), E_TIMEOUT);
        assert_eq!(eval_code_for("lxapp eval timed out"), E_TIMEOUT);
        assert_eq!(
            coded(E_TIMEOUT, "page eval timed out").reason(),
            Some(EVAL_TIMED_OUT)
        );
        assert_eq!(
            coded(E_TIMEOUT, "E_TIMEOUT: waitFor '#save' (visible)").reason(),
            Some(AUTOMATION_WAIT_TIMED_OUT)
        );
        assert_eq!(
            coded(E_INVALID_STATE, "webview not drawn: <webview> web").reason(),
            Some(WEBVIEW_NOT_READY)
        );
        assert_eq!(
            eval_code_for("page is not active: detail"),
            E_PAGE_NOT_ACTIVE
        );
        assert_eq!(
            eval_code_for("WebView destroyed during JavaScript evaluation"),
            E_PAGE_NOT_ACTIVE
        );
    }

    #[test]
    fn page_data_names_the_target_and_the_current_instance() {
        let current = PageRef {
            name: Some("home".into()),
            path: "pages/home/index".into(),
            instance_id: "a1b2".into(),
        };
        assert_eq!(
            page_data(Some("detail"), None, Some(&current)),
            json!({
                "page": "detail",
                "current": { "name": "home", "path": "pages/home/index", "instanceId": "a1b2" },
            })
        );
        let unnamed = PageRef {
            name: None,
            path: "pages/raw/index".into(),
            instance_id: "c3d4".into(),
        };
        assert_eq!(
            page_data(None, Some(&unnamed), None),
            json!({ "page": "pages/raw/index", "instanceId": "c3d4" })
        );
        assert_eq!(page_data(None, None, None), json!({}));
    }

    #[test]
    fn coded_errors_carry_code_message_and_data() {
        let error = with_json_data(
            coded(E_PAGE_NOT_ACTIVE, "page is not active: detail"),
            &json!({ "page": "detail", "n": 3 }),
        );
        assert_eq!(error.code, E_PAGE_NOT_ACTIVE);
        assert_eq!(error.message, "page is not active: detail");
        assert_eq!(error.reason(), None);
        let Some(ErrorData::Object(fields)) = error.data else {
            panic!("expected object data");
        };
        assert_eq!(
            fields.get("page").and_then(ErrorData::as_str),
            Some("detail")
        );
        assert!(fields.contains_key("n"));
    }

    #[test]
    fn a_shared_framework_code_carries_its_automation_reason() {
        let missing = coded(E_NOT_FOUND, "Element not found: #save");
        assert_eq!(missing.code, lingxia_error::code::NOT_FOUND);
        assert_eq!(missing.reason(), Some(ELEMENT_NOT_FOUND));
        let late = coded(E_TIMEOUT, "E_TIMEOUT: waitFor '#save' (visible)");
        assert_eq!(late.code, lingxia_error::code::TIMEOUT);
        assert_eq!(late.reason(), Some(AUTOMATION_WAIT_TIMED_OUT));
        assert_eq!(late.name, "TimeoutError");
        assert_eq!(
            coded(E_NOT_SUPPORTED, "E_NOT_SUPPORTED: no HUD").reason(),
            None
        );
        let page = coded(
            E_NOT_FOUND,
            "unknown page name: nope (this session knows: home)",
        );
        assert_eq!(page.reason(), Some(PAGE_NOT_FOUND));
        let stale = coded(E_NOT_FOUND, "stale_ref: @e3 is gone");
        assert_eq!(stale.reason(), Some(STALE_TARGET));
        for reason in [
            ELEMENT_NOT_FOUND,
            AUTOMATION_WAIT_TIMED_OUT,
            PAGE_NOT_FOUND,
            HOST_RUN_REQUIRED,
        ] {
            assert!(lingxia_error::reason_code(reason).is_some(), "{reason}");
        }
    }

    #[test]
    fn a_displayed_framework_error_keeps_its_code_and_reason() {
        let message = lingxia_error::Error::invalid_state("stack is full")
            .with_reason("stackFull")
            .to_string();
        assert_eq!(code_for(&message), E_INVALID_STATE);
        assert_eq!(coded(E_INVALID_STATE, message).reason(), Some("stackFull"));
        let pin = "a page's environment is pinned only inside a host automation run (lxdev test)";
        assert_eq!(code_for(pin), E_INVALID_STATE);
        assert_eq!(
            coded(E_INVALID_STATE, pin).reason(),
            Some(HOST_RUN_REQUIRED)
        );
        let foreign = "E_INVALID_STATE: stack is full (elementNotFound)";
        assert_eq!(coded(E_INVALID_STATE, foreign).reason(), None);
        assert_eq!(code_for("E_NOPE: made up"), E_INTERNAL);
    }
}
