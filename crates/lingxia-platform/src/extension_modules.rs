//! The module registry of a host whose platform side is Rust (Windows): modules live on the
//! UI thread that registered them, and each call, cancel and cancel handler runs there.

use crate::extension_channel::{PlatformCall, PlatformFailure};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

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
/// `E_TIMEOUT` at the call's deadline. Once the Rust side abandons the call, answering is a no-op.
pub struct NativeExtensionReply {
    call_id: u64,
    name: String,
    state: Arc<ReplyState>,
}

type CancelHandler = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct ReplyState(Mutex<ReplyInner>);

#[derive(Default)]
struct ReplyInner {
    answered: bool,
    cancelled: bool,
    on_cancel: Option<CancelHandler>,
}

impl ReplyState {
    fn inner(&self) -> MutexGuard<'_, ReplyInner> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// True for the first answer, cancel included; the call is then no longer open.
    fn claim(&self, call_id: u64) -> bool {
        let first = !std::mem::replace(&mut self.inner().answered, true);
        if first && let Some(calls) = open().as_mut() {
            calls.remove(&call_id);
        }
        first
    }
}

impl NativeExtensionReply {
    /// Answers with a JSON value.
    pub fn resolve(self, json: impl Into<String>) {
        if self.state.claim(self.call_id) {
            answer(self.call_id, Ok(json.into()));
        }
    }

    /// Refuses with a code the Rust side matches on.
    pub fn reject(self, code: impl Into<String>, message: impl Into<String>) {
        if self.state.claim(self.call_id) {
            answer(self.call_id, Err(PlatformFailure::new(code, message)));
        }
    }

    /// Runs `handler` on the UI thread, at most once, if the Rust side abandons this call
    /// unanswered (its caller gone or past its deadline): dismiss what the call put up there. A
    /// later handler replaces an earlier one.
    pub fn on_cancel(&self, handler: impl FnOnce() + Send + 'static) {
        let mut inner = self.state.inner();
        if inner.cancelled {
            drop(inner);
            post(Task::Handler(Box::new(handler)));
        } else if !inner.answered {
            inner.on_cancel = Some(Box::new(handler));
        }
    }
}

impl Drop for NativeExtensionReply {
    fn drop(&mut self) {
        if self.state.claim(self.call_id) {
            let why = if std::thread::panicking() {
                "panicked"
            } else {
                "dropped its reply unanswered"
            };
            answer(
                self.call_id,
                Err(PlatformFailure::new(
                    "E_INTERNAL",
                    format!("{} {why}", self.name),
                )),
            );
        }
    }
}

fn answer(call_id: u64, result: Result<String, PlatformFailure>) {
    #[cfg(test)]
    tests::ANSWERS.lock().unwrap().push(call_id);
    match result {
        Ok(json) => crate::extension_channel::resolve(call_id, json),
        Err(failure) => crate::extension_channel::reject(call_id, failure),
    };
}

/// The reply of every call delivered and neither answered nor cancelled.
static OPEN: Mutex<Option<HashMap<u64, Arc<ReplyState>>>> = Mutex::new(None);

fn open() -> MutexGuard<'static, Option<HashMap<u64, Arc<ReplyState>>>> {
    OPEN.lock().unwrap_or_else(|p| p.into_inner())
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

/// Work for the UI thread. Queued, so the wake-up that announces it carries nothing.
pub(crate) enum Task {
    Call(PlatformCall),
    Cancel(u64),
    Handler(CancelHandler),
}

static TASKS: Mutex<VecDeque<Task>> = Mutex::new(VecDeque::new());
/// Wakes the UI thread to [`drain`]; false when it could not be reached.
static WAKE: OnceLock<fn() -> bool> = OnceLock::new();

fn tasks() -> MutexGuard<'static, VecDeque<Task>> {
    TASKS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Sets how [`post`] wakes the UI thread; the first setting stays.
pub(crate) fn set_wake(wake: fn() -> bool) {
    let _ = WAKE.set(wake);
}

/// Queues `task` for the UI thread and wakes it; false when it could not be woken.
pub(crate) fn post(task: Task) -> bool {
    tasks().push_back(task);
    WAKE.get().is_some_and(|wake| wake())
}

/// Takes call `call_id` back out of the queue; false when the UI thread already took it.
pub(crate) fn withdraw(call_id: u64) -> bool {
    let mut tasks = tasks();
    let before = tasks.len();
    tasks.retain(|task| !matches!(task, Task::Call(call) if call.call_id == call_id));
    tasks.len() < before
}

/// Runs every queued task, on the UI thread.
pub(crate) fn drain() {
    // A module may pump a modal loop and re-enter here, so the lock is not held while it runs.
    loop {
        let next = tasks().pop_front();
        match next {
            Some(Task::Call(call)) => run(call),
            Some(Task::Cancel(call_id)) => cancel(call_id),
            Some(Task::Handler(handler)) => run_handler(handler),
            None => break,
        }
    }
}

/// Runs `call` on the calling thread's module for its extension id.
fn run(call: PlatformCall) {
    let module = MODULES.with_borrow(|modules| modules.get(&call.extension).cloned());
    let Some(module) = module else {
        answer(
            call.call_id,
            Err(PlatformFailure::new(
                "E_NOT_SUPPORTED",
                format!("no platform module for native extension {}", call.extension),
            )),
        );
        return;
    };
    let state = Arc::new(ReplyState::default());
    open()
        .get_or_insert_with(HashMap::new)
        .insert(call.call_id, state.clone());
    let reply = NativeExtensionReply {
        call_id: call.call_id,
        name: format!("{}.{}", call.extension, call.method),
        state: state.clone(),
    };
    let ran = catch_unwind(AssertUnwindSafe(|| {
        module.call(&call.method, &call.payload, reply)
    }));
    // A module that kept its reply and then panicked has not answered yet.
    if ran.is_err() && state.claim(call.call_id) {
        answer(
            call.call_id,
            Err(PlatformFailure::new(
                "E_INTERNAL",
                format!("{}.{} panicked", call.extension, call.method),
            )),
        );
    }
}

/// The Rust side abandoned `call_id`: its reply's later answers are no-ops, and its cancel
/// handler runs.
fn cancel(call_id: u64) {
    let Some(state) = open().as_mut().and_then(|calls| calls.remove(&call_id)) else {
        return;
    };
    let handler = {
        let mut inner = state.inner();
        if std::mem::replace(&mut inner.answered, true) {
            return;
        }
        inner.cancelled = true;
        inner.on_cancel.take()
    };
    if let Some(handler) = handler {
        run_handler(handler);
    }
}

fn run_handler(handler: CancelHandler) {
    if catch_unwind(AssertUnwindSafe(handler)).is_err() {
        log::error!("a native extension module's cancel handler panicked");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::extension_channel::call;
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Condvar, Mutex};
    use std::thread::ThreadId;
    use std::time::Duration;

    pub(crate) const EXTENSION: &str = "com.test.modules";

    /// Every answer that crossed to the Rust side, by call id.
    pub(super) static ANSWERS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

    fn crossed(call_id: u64) -> usize {
        ANSWERS
            .lock()
            .unwrap()
            .iter()
            .filter(|id| **id == call_id)
            .count()
    }

    /// Replies the module kept, by method.
    static KEPT: Mutex<Vec<(String, NativeExtensionReply)>> = Mutex::new(Vec::new());

    /// The threads cancel handlers ran on, by method.
    static CANCELLED: (Mutex<Vec<(String, ThreadId)>>, Condvar) =
        (Mutex::new(Vec::new()), Condvar::new());

    fn record_cancel(method: &str) -> impl FnOnce() + Send + 'static {
        let method = method.to_string();
        move || {
            let (ran, changed) = &CANCELLED;
            ran.lock()
                .unwrap()
                .push((method, std::thread::current().id()));
            changed.notify_all();
        }
    }

    /// Waits until `method`'s cancel handler has run, then gives every thread it ran on.
    fn cancel_ran_on(method: &str) -> Vec<ThreadId> {
        let (ran, changed) = &CANCELLED;
        let threads = |ran: &Vec<(String, ThreadId)>| -> Vec<ThreadId> {
            ran.iter()
                .filter(|(of, _)| of == method)
                .map(|(_, thread)| *thread)
                .collect()
        };
        let ran = changed
            .wait_timeout_while(ran.lock().unwrap(), Duration::from_secs(5), |ran| {
                threads(ran).is_empty()
            })
            .unwrap()
            .0;
        // Long enough for a second run, were there one.
        drop(ran);
        std::thread::sleep(Duration::from_millis(50));
        threads(&CANCELLED.0.lock().unwrap())
    }

    fn kept(method: &str) -> NativeExtensionReply {
        let mut kept = KEPT.lock().unwrap();
        let at = kept
            .iter()
            .position(|(of, _)| of == method)
            .expect("the module kept the reply");
        kept.remove(at).1
    }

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
                "keep_watching" => {
                    reply.on_cancel(record_cancel(method));
                    KEPT.lock().unwrap().push((method.to_string(), reply));
                }
                "keep" => KEPT.lock().unwrap().push((method.to_string(), reply)),
                _ => panic!("module failed"),
            }
        }
    }

    /// Stands in for the Windows UI thread: it registers the module and drains on each wake.
    fn ui() -> &'static (Mutex<Sender<()>>, ThreadId) {
        static UI: OnceLock<(Mutex<Sender<()>>, ThreadId)> = OnceLock::new();
        UI.get_or_init(|| {
            let (tx, rx) = channel::<()>();
            let thread = std::thread::spawn(move || {
                register(Scanner {
                    kept: RefCell::new(None),
                });
                for () in rx {
                    drain();
                }
            });
            set_wake(|| ui().0.lock().unwrap().send(()).is_ok());
            (Mutex::new(tx), thread.thread().id())
        })
    }

    pub(crate) fn deliver(call: PlatformCall) -> Result<(), PlatformFailure> {
        ui();
        let call_id = call.call_id;
        if !post(Task::Call(call)) && withdraw(call_id) {
            return Err(PlatformFailure::new("E_INTERNAL", "the UI thread is gone"));
        }
        Ok(())
    }

    pub(crate) fn cancel(call_id: u64) {
        post(Task::Cancel(call_id));
    }

    fn on(
        method: &str,
        deadline: Duration,
    ) -> impl Future<Output = Result<String, PlatformFailure>> {
        call(EXTENSION, method, "[1]".into(), deadline)
    }

    #[tokio::test]
    async fn a_module_answers_once_on_its_ui_thread_and_survives_a_panic() {
        let on = |method| on(method, Duration::from_secs(5));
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
    async fn an_abandoned_call_runs_its_cancel_handler_once_on_the_ui_thread() {
        let failure = on("keep_watching", Duration::from_millis(20))
            .await
            .unwrap_err();
        assert_eq!(failure.code, "E_TIMEOUT");
        assert_eq!(cancel_ran_on("keep_watching"), [ui().1]);

        let reply = kept("keep_watching");
        let call_id = reply.call_id;
        assert!(!open().as_ref().is_some_and(|o| o.contains_key(&call_id)));
        reply.resolve("\"late\"");
        assert_eq!(crossed(call_id), 0, "a late answer stays on this side");
    }

    #[tokio::test]
    async fn a_cancel_handler_registered_after_the_cancel_still_runs_on_the_ui_thread() {
        let failure = on("keep", Duration::from_millis(20)).await.unwrap_err();
        assert_eq!(failure.code, "E_TIMEOUT");
        let reply = kept("keep");
        // The cancel reaches the UI thread after the timeout; wait for it to land.
        let call_id = reply.call_id;
        for _ in 0..500 {
            if !open().as_ref().is_some_and(|o| o.contains_key(&call_id)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        reply.on_cancel(record_cancel("keep"));
        assert_eq!(cancel_ran_on("keep"), [ui().1]);
        drop(reply);
        assert_eq!(
            crossed(call_id),
            0,
            "a cancelled reply is not refused on drop"
        );
    }

    #[tokio::test]
    async fn an_answered_call_leaves_no_open_reply() {
        assert_eq!(on("echo", Duration::from_secs(5)).await.unwrap(), "[1]");
        assert_eq!(
            on("drop", Duration::from_secs(5)).await.unwrap_err().code,
            "E_INTERNAL"
        );
        let open = open();
        let ours = ANSWERS.lock().unwrap().clone();
        assert!(
            ours.iter()
                .all(|id| !open.as_ref().is_some_and(|o| o.contains_key(id)))
        );
    }

    #[tokio::test]
    async fn an_unregistered_extension_is_not_supported() {
        let refused = call(
            "com.test.modules.none",
            "echo",
            "1".into(),
            Duration::from_secs(5),
        )
        .await
        .unwrap_err();
        assert_eq!(refused.code, "E_NOT_SUPPORTED");
    }
}
