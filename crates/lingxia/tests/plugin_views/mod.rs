//! Plugin pages with Views that connect at once, for tests of what native code opens.
#![allow(dead_code)]

use lxapp::{
    GpuPageView, GpuStateWrite, GpuViewEvent, GpuViewGeneration, GpuViewMessage, LeaveReason,
    PageInstance,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// A View that connects and draws at once, as a page's does once its module ran.
pub struct View {
    pub page: PageInstance,
    this: Weak<View>,
    connection: Mutex<Option<GpuViewGeneration>>,
    replies: Mutex<HashMap<String, Result<Value, String>>>,
    /// Whether the person may leave, and whether only a back handler was asked.
    pub asked: Mutex<Vec<(LeaveReason, bool)>>,
}

static VIEWS: Mutex<Vec<Weak<View>>> = Mutex::new(Vec::new());
/// Views stay in the making, so that whoever opens a page goes on waiting for it.
pub static HELD: AtomicBool = AtomicBool::new(false);
/// Views cannot be made.
pub static BROKEN: AtomicBool = AtomicBool::new(false);

pub struct Views;

impl lxapp::GpuPageViewFactory for Views {
    fn create(&self, page: PageInstance) -> lxapp::GpuViewCreation {
        if BROKEN.load(Ordering::SeqCst) {
            let error = lingxia::Error::internal("no View");
            return Box::pin(std::future::ready(Err(error)));
        }
        let view = Arc::new_cyclic(|this| View {
            page,
            this: this.clone(),
            connection: Mutex::default(),
            replies: Mutex::default(),
            asked: Mutex::default(),
        });
        VIEWS.lock().unwrap().push(Arc::downgrade(&view));
        Box::pin(async move {
            while HELD.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Ok(view as Arc<dyn GpuPageView>)
        })
    }
}

impl GpuPageView for View {
    fn deliver(&self, _: GpuViewGeneration, message: GpuViewMessage) -> lingxia::Result<()> {
        if let GpuViewMessage::Reply { id, outcome } = message {
            let outcome = outcome.map_err(|error| error.code);
            self.replies.lock().unwrap().insert(id, outcome);
        }
        Ok(())
    }
    fn write_state(&self, _: GpuViewGeneration, _: GpuStateWrite) -> lingxia::Result<()> {
        Ok(())
    }
    fn connect(&self, generation: GpuViewGeneration) -> lingxia::Result<()> {
        let view = self.this.upgrade().unwrap();
        std::thread::spawn(move || {
            let endpoint = view.clone() as Arc<dyn GpuPageView>;
            let connected = GpuViewEvent::Connected;
            // Refused when the page closed meanwhile.
            if view
                .page
                .gpu_view_event(&endpoint, generation, connected)
                .is_ok()
            {
                *view.connection.lock().unwrap() = Some(generation);
                view.page.gpu_frame_presented(&endpoint);
            }
        });
        Ok(())
    }
    fn request_leave(&self, reason: LeaveReason, back_only: bool) -> lingxia::Result<()> {
        self.asked.lock().unwrap().push((reason, back_only));
        Ok(())
    }
    fn update_environment(&self, _: lxapp::PageViewEnvironment) -> lingxia::Result<()> {
        Ok(())
    }
    fn reload(&self) -> lingxia::Result<()> {
        *self.connection.lock().unwrap() = None;
        Ok(())
    }
    fn park(&self) -> lingxia::Result<()> {
        Ok(())
    }
    fn retain_surface(&self, _: bool) -> lingxia::Result<()> {
        Ok(())
    }
    fn dispose(&self) {}
}

pub fn view(id: &str) -> Option<Arc<View>> {
    let views = VIEWS.lock().unwrap();
    let mut views = views.iter().filter_map(Weak::upgrade);
    views.find(|view| view.page.instance_id_string() == id)
}

/// The View calls `action` of page `id`; what it answers.
pub async fn calls(id: &str, action: &str) -> Result<Value, String> {
    calls_with(id, action, None).await
}

pub async fn calls_with(id: &str, action: &str, params: Option<Value>) -> Result<Value, String> {
    let (view, generation) = connected(id).await;
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let call = format!("{action}-{}", CALLS.fetch_add(1, Ordering::Relaxed));
    let event = GpuViewEvent::Call {
        id: call.clone(),
        method: action.into(),
        params,
        sent_us: 0,
    };
    let endpoint = view.clone() as Arc<dyn GpuPageView>;
    view.page
        .gpu_view_event(&endpoint, generation, event)
        .unwrap();
    until("the action answers", async || {
        view.replies.lock().unwrap().remove(&call)
    })
    .await
}

async fn connected(id: &str) -> (Arc<View>, GpuViewGeneration) {
    until("the page connects", async || {
        let view = view(id)?;
        let generation = (*view.connection.lock().unwrap())?;
        Some((view, generation))
    })
    .await
}

/// The View opens a channel to `topic` of page `id`.
pub async fn opens_channel(id: &str, topic: &str) {
    let (view, generation) = connected(id).await;
    let event = GpuViewEvent::ChannelOpen {
        id: "channel".into(),
        topic: topic.into(),
        params: None,
    };
    let endpoint = view.clone() as Arc<dyn GpuPageView>;
    view.page
        .gpu_view_event(&endpoint, generation, event)
        .unwrap();
}

#[track_caller]
pub fn until<T>(what: &str, mut is: impl AsyncFnMut() -> Option<T>) -> impl Future<Output = T> {
    let line = std::panic::Location::caller().line();
    async move {
        for _ in 0..300 {
            if let Some(value) = is().await {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never: {what}, asked in line {line}");
    }
}

pub fn write(dir: &std::path::Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

pub fn plugin(id: &str) -> String {
    json!({
        "minRuntime": env!("CARGO_PKG_VERSION"),
        "lxPluginId": id, "version": "1.0.0", "logic": true, "renderer": "gpu",
        "pages": [{ "name": "signin", "path": "pages/signin/index.js" }],
    })
    .to_string()
}
