//! The module registry of a host whose platform side is Rust (Windows): modules live on the
//! UI thread that registered them, and each call runs there.

use crate::extension_channel::{PlatformCall, PlatformFailure, reject, resolve};
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A native extension's platform side, registered by the host app for its extension id.
/// [`call`](Self::call) runs on the UI thread; answer through `reply` from any thread.
pub trait NativeExtensionModule: 'static {
    /// The extension id, as in the extension's `Cargo.toml`.
    fn id(&self) -> &str;
    /// Answers `method` with a JSON `payload`.
    fn call(&self, method: &str, payload: &str, reply: NativeExtensionReply);
}

/// The answer to one call. Resolving or rejecting consumes it; dropping it unanswered, or a
/// panic in the module, refuses the call with `E_INTERNAL`, and a reply kept unanswered fails
/// `E_TIMEOUT` at the call's deadline.
pub struct NativeExtensionReply {
    call_id: u64,
    name: String,
    answered: Arc<AtomicBool>,
}

impl NativeExtensionReply {
    /// Answers with a JSON value.
    pub fn resolve(self, json: impl Into<String>) {
        if self.claim() {
            resolve(self.call_id, json.into());
        }
    }

    /// Refuses with a code the Rust side matches on.
    pub fn reject(self, code: impl Into<String>, message: impl Into<String>) {
        if self.claim() {
            reject(self.call_id, PlatformFailure::new(code, message));
        }
    }

    fn claim(&self) -> bool {
        !self.answered.swap(true, Ordering::AcqRel)
    }
}

impl Drop for NativeExtensionReply {
    fn drop(&mut self) {
        if self.claim() {
            let why = if std::thread::panicking() {
                "panicked"
            } else {
                "dropped its reply unanswered"
            };
            reject(
                self.call_id,
                PlatformFailure::new("E_INTERNAL", format!("{} {why}", self.name)),
            );
        }
    }
}

thread_local! {
    static MODULES: RefCell<HashMap<String, Rc<dyn NativeExtensionModule>>> =
        RefCell::new(HashMap::new());
}

/// Registers `module` on the calling thread; a later module with the same id replaces it.
pub(crate) fn register(module: impl NativeExtensionModule) {
    let id = module.id().to_string();
    let replaced = MODULES.with_borrow_mut(|modules| modules.insert(id.clone(), Rc::new(module)));
    if replaced.is_some() {
        log::warn!("native extension module {id} registered twice; the later one answers");
    }
}

/// Runs `call` on the calling thread's module for its extension id.
pub(crate) fn run(call: PlatformCall) {
    let module = MODULES.with_borrow(|modules| modules.get(&call.extension).cloned());
    let Some(module) = module else {
        reject(
            call.call_id,
            PlatformFailure::new(
                "E_NOT_SUPPORTED",
                format!("no platform module for native extension {}", call.extension),
            ),
        );
        return;
    };
    let answered = Arc::new(AtomicBool::new(false));
    let reply = NativeExtensionReply {
        call_id: call.call_id,
        name: format!("{}.{}", call.extension, call.method),
        answered: answered.clone(),
    };
    let ran = catch_unwind(AssertUnwindSafe(|| {
        module.call(&call.method, &call.payload, reply)
    }));
    // A module that kept its reply and then panicked has not answered yet.
    if ran.is_err() && !answered.swap(true, Ordering::AcqRel) {
        reject(
            call.call_id,
            PlatformFailure::new(
                "E_INTERNAL",
                format!("{}.{} panicked", call.extension, call.method),
            ),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::extension_channel::call;
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Mutex, OnceLock};
    use std::thread::ThreadId;

    pub(crate) const EXTENSION: &str = "com.test.modules";

    struct Scanner {
        kept: RefCell<Option<NativeExtensionReply>>,
    }

    impl NativeExtensionModule for Scanner {
        fn id(&self) -> &str {
            EXTENSION
        }

        fn call(&self, method: &str, payload: &str, reply: NativeExtensionReply) {
            match method {
                "echo" => reply.resolve(payload),
                "where" => reply.resolve(format!("\"{:?}\"", std::thread::current().id())),
                "refuse" => reply.reject("SCAN_CANCELLED", "user"),
                "later" => {
                    std::thread::spawn(move || reply.resolve("\"later\""));
                }
                "drop" => drop(reply),
                "keep_then_panic" => {
                    *self.kept.borrow_mut() = Some(reply);
                    panic!("module failed");
                }
                _ => panic!("module failed"),
            }
        }
    }

    /// Stands in for the Windows UI thread: it registers the module and runs each call.
    fn ui() -> &'static (Mutex<Sender<PlatformCall>>, ThreadId) {
        static UI: OnceLock<(Mutex<Sender<PlatformCall>>, ThreadId)> = OnceLock::new();
        UI.get_or_init(|| {
            let (tx, rx) = channel::<PlatformCall>();
            let thread = std::thread::spawn(move || {
                register(Scanner {
                    kept: RefCell::new(None),
                });
                for call in rx {
                    run(call);
                }
            });
            (Mutex::new(tx), thread.thread().id())
        })
    }

    pub(crate) fn deliver(call: PlatformCall) -> Result<(), PlatformFailure> {
        ui().0
            .lock()
            .unwrap()
            .send(call)
            .map_err(|_| PlatformFailure::new("E_INTERNAL", "the UI thread is gone"))
    }

    #[tokio::test]
    async fn a_module_answers_once_on_its_ui_thread_and_survives_a_panic() {
        let on = |method| {
            call(
                EXTENSION,
                method,
                "[1]".into(),
                std::time::Duration::from_secs(5),
            )
        };
        assert_eq!(on("echo").await.unwrap(), "[1]");
        assert_eq!(on("where").await.unwrap(), format!("\"{:?}\"", ui().1));
        assert_eq!(
            on("refuse").await.unwrap_err(),
            PlatformFailure::new("SCAN_CANCELLED", "user")
        );
        assert_eq!(on("later").await.unwrap(), "\"later\"");
        let internal = |message: &str| PlatformFailure::new("E_INTERNAL", message);
        assert_eq!(
            on("drop").await.unwrap_err(),
            internal("com.test.modules.drop dropped its reply unanswered")
        );
        assert_eq!(
            on("panic").await.unwrap_err(),
            internal("com.test.modules.panic panicked")
        );
        assert_eq!(
            on("keep_then_panic").await.unwrap_err(),
            internal("com.test.modules.keep_then_panic panicked")
        );
        assert_eq!(on("echo").await.unwrap(), "[1]", "the UI thread survives");
    }

    #[tokio::test]
    async fn an_unregistered_extension_is_not_supported() {
        let refused = call(
            "com.test.modules.none",
            "echo",
            "1".into(),
            std::time::Duration::from_secs(5),
        )
        .await
        .unwrap_err();
        assert_eq!(refused.code, "E_NOT_SUPPORTED");
    }
}
