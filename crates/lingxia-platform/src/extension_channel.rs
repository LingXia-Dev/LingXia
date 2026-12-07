//! Calls from a native extension's Rust side to its platform side: the Kotlin, Swift, ArkTS or
//! (on Windows) Rust module the host app registers for that extension id, or a Rust handler
//! from [`handle`].
//! The platform side answers each call once, on any thread, with [`resolve`] or [`reject`].

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::oneshot;

/// One call for a platform side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformCall {
    pub extension: String,
    pub method: String,
    /// JSON.
    pub payload: String,
    /// Names this call in [`resolve`] or [`reject`].
    pub call_id: u64,
}

/// A platform side's refusal: a code the Rust side matches on, and a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformFailure {
    pub code: String,
    pub message: String,
}

impl PlatformFailure {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

type Answered = Pin<Box<dyn Future<Output = Result<String, PlatformFailure>> + Send>>;
type Handler = Arc<dyn Fn(String, String) -> Answered + Send + Sync>;
type Answer = oneshot::Sender<Result<String, PlatformFailure>>;

static HANDLERS: RwLock<Option<HashMap<String, Handler>>> = RwLock::new(None);
static PENDING: Mutex<Option<HashMap<u64, Answer>>> = Mutex::new(None);
static NEXT_CALL: AtomicU64 = AtomicU64::new(1);

/// Answers `extension`'s platform calls in Rust, `handler(method, payload)` resolving to JSON;
/// that extension's calls then never reach a platform module. A later handler replaces it.
pub fn handle<F, A>(extension: &str, handler: F)
where
    F: Fn(String, String) -> A + Send + Sync + 'static,
    A: Future<Output = Result<String, PlatformFailure>> + Send + 'static,
{
    let handler: Handler = Arc::new(move |method, payload| Box::pin(handler(method, payload)));
    HANDLERS
        .write()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(extension.to_string(), handler);
}

/// Calls `method` on `extension`'s platform side with a JSON `payload`; resolves to its JSON
/// answer, or `E_TIMEOUT` when none arrives within `deadline`. Dropping the future forgets the
/// call, and a late answer is ignored.
pub async fn call(
    extension: &str,
    method: &str,
    payload: String,
    deadline: Duration,
) -> Result<String, PlatformFailure> {
    let timed_out = || {
        PlatformFailure::new(
            "E_TIMEOUT",
            format!("{extension}.{method} was not answered within {deadline:?}"),
        )
    };
    let handler = HANDLERS
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|handlers| handlers.get(extension).cloned());
    if let Some(handler) = handler {
        return tokio::time::timeout(deadline, handler(method.to_string(), payload))
            .await
            .unwrap_or_else(|_| Err(timed_out()));
    }
    let call_id = NEXT_CALL.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    pending()
        .get_or_insert_with(HashMap::new)
        .insert(call_id, tx);
    let _forget = Forget(call_id);
    deliver(PlatformCall {
        extension: extension.to_string(),
        method: method.to_string(),
        payload,
        call_id,
    })?;
    match tokio::time::timeout(deadline, rx).await {
        Ok(answer) => answer.unwrap_or_else(|_| {
            Err(PlatformFailure::new(
                "E_INTERNAL",
                format!("native extension {extension} dropped call {method}"),
            ))
        }),
        Err(_) => Err(timed_out()),
    }
}

/// Hands `call` to this platform's module registry, which answers through [`resolve`] or
/// [`reject`].
fn deliver(call: PlatformCall) -> Result<(), PlatformFailure> {
    #[cfg(test)]
    return tests::deliver(call);
    #[cfg(all(not(test), target_os = "android"))]
    return crate::android::deliver_extension_call(call);
    #[cfg(all(not(test), any(target_os = "ios", target_os = "macos")))]
    return crate::apple::deliver_extension_call(call);
    #[cfg(all(not(test), target_env = "ohos"))]
    return crate::harmony::deliver_extension_call(call);
    #[cfg(all(not(test), target_os = "windows"))]
    return crate::windows::deliver_extension_call(call);
    #[allow(unreachable_code)]
    Err(PlatformFailure::new(
        "E_NOT_SUPPORTED",
        format!(
            "this platform has no module for native extension {}; answer it with lingxia::extension_platform::handle",
            call.extension
        ),
    ))
}

/// Answers `call_id`; false when nothing waits for it.
pub fn resolve(call_id: u64, json: String) -> bool {
    answer(call_id, Ok(json))
}

/// Refuses `call_id`; false when nothing waits for it.
pub fn reject(call_id: u64, failure: PlatformFailure) -> bool {
    answer(call_id, Err(failure))
}

fn answer(call_id: u64, result: Result<String, PlatformFailure>) -> bool {
    let sender = pending().as_mut().and_then(|calls| calls.remove(&call_id));
    sender.is_some_and(|sender| sender.send(result).is_ok())
}

fn pending() -> std::sync::MutexGuard<'static, Option<HashMap<u64, Answer>>> {
    PENDING.lock().unwrap_or_else(|p| p.into_inner())
}

struct Forget(u64);

impl Drop for Forget {
    fn drop(&mut self) {
        if let Some(calls) = pending().as_mut() {
            calls.remove(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    /// `never` calls the platform side left unanswered, by extension.
    static NEVER: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

    fn unanswered(extension: &str) -> u64 {
        let never = NEVER.lock().unwrap();
        let (_, id) = never
            .iter()
            .find(|(of, _)| of == extension)
            .expect("the call was delivered");
        *id
    }

    /// Stands in for a platform's module registry.
    pub(super) fn deliver(call: PlatformCall) -> Result<(), PlatformFailure> {
        if call
            .extension
            .starts_with(crate::extension_modules::tests::EXTENSION)
        {
            return crate::extension_modules::tests::deliver(call);
        }
        match call.method.as_str() {
            "echo" => {
                std::thread::spawn(move || resolve(call.call_id, call.payload));
                Ok(())
            }
            "refuse" => {
                reject(call.call_id, PlatformFailure::new("SCAN_CANCELLED", "user"));
                Ok(())
            }
            "never" => {
                NEVER.lock().unwrap().push((call.extension, call.call_id));
                Ok(())
            }
            _ => Err(PlatformFailure::new("E_NOT_SUPPORTED", call.method)),
        }
    }

    #[tokio::test]
    async fn the_platform_side_answers_or_refuses_from_any_thread() {
        assert_eq!(
            call("com.test.a", "echo", "[1]".into(), WAIT)
                .await
                .unwrap(),
            "[1]"
        );
        let refused = call("com.test.a", "refuse", "null".into(), WAIT)
            .await
            .unwrap_err();
        assert_eq!(refused, PlatformFailure::new("SCAN_CANCELLED", "user"));
        let undelivered = call("com.test.a", "other", "null".into(), WAIT)
            .await
            .unwrap_err();
        assert_eq!(undelivered.code, "E_NOT_SUPPORTED");
        assert!(!resolve(u64::MAX, "late".into()));
    }

    #[tokio::test]
    async fn a_rust_handler_answers_its_extension_only() {
        handle("com.test.rust", |method, payload| async move {
            Ok(format!("{{\"{method}\":{payload}}}"))
        });
        assert_eq!(
            call("com.test.rust", "echo", "1".into(), WAIT)
                .await
                .unwrap(),
            "{\"echo\":1}"
        );
        assert_eq!(
            call("com.test.other", "echo", "1".into(), WAIT)
                .await
                .unwrap(),
            "1",
            "another extension still reaches the platform module"
        );
    }

    #[tokio::test]
    async fn a_dropped_call_is_forgotten_and_its_late_answer_ignored() {
        let mut call = Box::pin(call("com.test.dropped", "never", "null".into(), WAIT));
        assert!(futures_poll_once(call.as_mut()).await.is_none());
        let id = unanswered("com.test.dropped");
        drop(call);
        assert!(!resolve(id, "\"late\"".into()));
    }

    #[tokio::test]
    async fn an_unanswered_call_times_out_and_its_late_answer_is_ignored() {
        let failure = call(
            "com.test.timeout",
            "never",
            "null".into(),
            Duration::from_millis(20),
        )
        .await
        .unwrap_err();
        assert_eq!(failure.code, "E_TIMEOUT");
        assert_eq!(
            failure.message,
            "com.test.timeout.never was not answered within 20ms"
        );
        let id = unanswered("com.test.timeout");
        assert!(!resolve(id, "\"late\"".into()));
    }

    #[tokio::test]
    async fn a_rust_handler_that_never_answers_times_out() {
        handle("com.test.slow", |_, _| std::future::pending());
        let failure = call(
            "com.test.slow",
            "wait",
            "null".into(),
            Duration::from_millis(20),
        )
        .await
        .unwrap_err();
        assert_eq!(failure.code, "E_TIMEOUT");
    }

    /// Polls `future` once, so the call is delivered and parked before it is dropped.
    async fn futures_poll_once<F: Future + Unpin>(future: F) -> Option<F::Output> {
        let mut future = future;
        std::future::poll_fn(|cx| {
            std::task::Poll::Ready(match Pin::new(&mut future).poll(cx) {
                std::task::Poll::Ready(output) => Some(output),
                std::task::Poll::Pending => None,
            })
        })
        .await
    }
}
