//! Run the real setup callback before the creating thread resumes, modeling
//! immediate native readiness and a worker that outruns instance registration.
//! Logic creation, registry lookup, cleanup, and snapshots use production code.
//! Surface-close dispatch is recorded without invoking platform UI.

use super::*;
use std::collections::HashMap;
use std::sync::atomic::AtomicUsize;
use std::sync::{OnceLock, Weak};

static HOSTS: OnceLock<Mutex<HashMap<String, Weak<TestHost>>>> = OnceLock::new();

type Setup = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub(crate) struct TestHost {
    deferred: Mutex<Option<std::sync::mpsc::Sender<Setup>>>,
    pub(crate) outcomes: Mutex<Vec<Result<(), String>>>,
    pub(crate) native_create_error: Mutex<Option<String>>,
    pub(crate) html_error: Mutex<Option<String>>,
    pub(crate) closed_surfaces: Mutex<Vec<(String, String)>>,
    pub(crate) html_loads: AtomicUsize,
    pub(crate) after_setup: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub(crate) on_allocation: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pub(crate) allocation_barrier: Mutex<Option<Arc<std::sync::Barrier>>>,
}

pub(crate) struct Registration(String);

impl Drop for Registration {
    fn drop(&mut self) {
        HOSTS.get().unwrap().lock().unwrap().remove(&self.0);
    }
}

impl TestHost {
    pub(crate) fn allocated(&self) {
        let barrier = self.allocation_barrier.lock().unwrap().clone();
        if let Some(barrier) = barrier {
            barrier.wait();
        }
        let hook = self.on_allocation.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
    }
    pub(crate) fn install(appid: &str) -> (Arc<Self>, Registration) {
        let host = Arc::new(Self::default());
        HOSTS
            .get_or_init(Default::default)
            .lock()
            .unwrap()
            .insert(appid.to_string(), Arc::downgrade(&host));
        (host, Registration(appid.to_string()))
    }

    pub(crate) fn defer_next_setup(&self) -> std::sync::mpsc::Receiver<Setup> {
        let (tx, rx) = std::sync::mpsc::channel();
        *self.deferred.lock().unwrap() = Some(tx);
        rx
    }

    pub(crate) fn run_setup(
        self: &Arc<Self>,
        page: &PageInstance,
        setup: impl Future<Output = Result<(), String>> + Send + 'static,
    ) {
        if let Some(tx) = self.deferred.lock().unwrap().take() {
            let host = self.clone();
            let page = page.clone();
            tx.send(Box::new(move || host.run_setup(&page, setup)))
                .unwrap();
            return;
        }
        let settle = || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async {
                tokio::time::timeout(Duration::from_secs(5), setup)
                    .await
                    .expect("page setup did not settle; possible registration-lock deadlock")
            })
        };
        let result = match self.native_create_error.lock().unwrap().clone() {
            Some(error) => Err(error),
            // On its own thread: a navigation that makes the page can run inside a runtime.
            None => std::thread::scope(|scope| scope.spawn(settle).join().unwrap()),
        };
        self.outcomes.lock().unwrap().push(result.clone());
        page.finish_webview_setup(result);
        let after = self.after_setup.lock().unwrap().take();
        if let Some(after) = after {
            after();
        }
    }

    pub(crate) fn load_html(&self) -> Result<(), lingxia_error::Error> {
        self.html_loads.fetch_add(1, Ordering::SeqCst);
        match self.html_error.lock().unwrap().clone() {
            Some(error) => Err(lingxia_error::Error::internal(error)),
            None => Ok(()),
        }
    }
}

pub(crate) fn for_page(page: &PageInstance) -> Option<Arc<TestHost>> {
    for_app(&page.appid())
}

pub(crate) fn for_app(appid: &str) -> Option<Arc<TestHost>> {
    HOSTS
        .get()?
        .lock()
        .unwrap()
        .get(appid)
        .and_then(Weak::upgrade)
}
