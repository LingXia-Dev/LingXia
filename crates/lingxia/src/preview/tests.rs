use super::*;
use lingxia_messaging::CallbackResult;
use lingxia_platform::traits::media_interaction::{
    MediaKind, PreviewMediaAdvance, PreviewMediaItem,
};
use lingxia_view::platform::Task;
use serde_json::{Value, json};
use tokio::sync::oneshot;

const MAIN: WindowId = WindowId(1);

#[derive(Default)]
struct Surface {
    states: Mutex<Vec<Value>>,
    inputs: Mutex<Vec<OverlayInput>>,
    focus: Mutex<Vec<bool>>,
    replies: Mutex<Vec<bool>>,
}

/// Dropping the boxed surface is the platform closing it.
struct Handle(Arc<Surface>, Arc<Mutex<u32>>);

impl Drop for Handle {
    fn drop(&mut self) {
        *self.1.lock().unwrap() += 1;
    }
}

impl OverlaySurface for Handle {
    fn write_state(&self, write: StateWrite) {
        let StateWrite::Snapshot { state, .. } = write else {
            panic!("the preview writes snapshots")
        };
        self.0.states.lock().unwrap().push(state);
    }
    fn send(&self, message: ToView) {
        let ToView::Reply { outcome, .. } = message else {
            panic!("the preview only replies")
        };
        self.0.replies.lock().unwrap().push(outcome.is_ok());
    }
    fn set_input(&self, input: OverlayInput) {
        self.0.inputs.lock().unwrap().push(input);
    }
    fn set_focus(&self, focused: bool) {
        self.0.focus.lock().unwrap().push(focused);
    }
    fn update_environment(&self, _: Value) {}
    fn automation(&self, _: Value, reply: crate::feedback::OverlayAutomationReply) {
        reply(Ok(Value::Null));
    }
}

#[derive(Default)]
struct Overlays {
    opened: Mutex<Vec<(Arc<Surface>, crate::feedback::OverlayLogic)>>,
    closed: Arc<Mutex<u32>>,
    timers: Mutex<Vec<(Duration, Task)>>,
}

impl WindowOverlays for Overlays {
    fn window_of(&self, _: Option<&str>) -> Option<WindowId> {
        Some(MAIN)
    }
    fn open(
        &self,
        _: WindowId,
        module: &'static str,
        _: crate::feedback::OverlayCover,
        logic: crate::feedback::OverlayLogic,
    ) -> Result<Box<dyn OverlaySurface>, String> {
        assert!(std::ptr::eq(module, PAGE));
        let surface = Arc::new(Surface::default());
        self.opened.lock().unwrap().push((surface.clone(), logic));
        Ok(Box::new(Handle(surface, self.closed.clone())))
    }
    fn after(&self, delay: Duration, task: Task) {
        self.timers.lock().unwrap().push((delay, task));
    }
}

impl Overlays {
    fn surface(&self, nth: usize) -> Arc<Surface> {
        self.opened.lock().unwrap()[nth].0.clone()
    }

    /// The page of the `nth` overlay calls `method`.
    fn call(&self, nth: usize, method: &str, params: Value) {
        let logic = self.opened.lock().unwrap()[nth].1.clone();
        logic(vec![ToLogic::Call {
            id: format!("c-{method}"),
            method: method.into(),
            params: Some(params),
            sent_us: 0,
        }]);
    }

    fn fire_timers(&self) -> Vec<Duration> {
        let timers = std::mem::take(&mut *self.timers.lock().unwrap());
        (timers.into_iter())
            .map(|(delay, task)| {
                task();
                delay
            })
            .collect()
    }
}

fn image(duration_ms: Option<u64>) -> PreviewMediaItem {
    PreviewMediaItem {
        path: "/tmp/picture.png".into(),
        media_type: MediaKind::Image,
        rotate: None,
        object_fit: None,
        duration_ms,
    }
}

fn start(
    previews: &Previews,
    items: Vec<PreviewMediaItem>,
    advance: PreviewMediaAdvance,
) -> (u64, oneshot::Receiver<CallbackResult>) {
    let (id, done) = lingxia_messaging::get_callback();
    previews
        .start(PreviewMediaRequest {
            appid: Some("app".into()),
            items,
            start_index: 0,
            advance,
            show_index_indicator: true,
            callback_id: id,
        })
        .unwrap();
    (id, done)
}

fn ended(done: &mut oneshot::Receiver<CallbackResult>) -> Value {
    match done.try_recv() {
        Ok(CallbackResult::Success(json)) => serde_json::from_str(&json).unwrap(),
        other => panic!("the session has not answered: {other:?}"),
    }
}

#[test]
fn a_preview_takes_the_window_and_closes_when_the_person_does() {
    let overlays = Arc::new(Overlays::default());
    let previews = Previews::new(overlays.clone());
    let (id, mut done) = start(&previews, vec![image(None)], PreviewMediaAdvance::Manual);
    let surface = overlays.surface(0);
    assert_eq!(*surface.inputs.lock().unwrap(), [OverlayInput::Block]);
    assert_eq!(*surface.focus.lock().unwrap(), [true]);
    let state = surface.states.lock().unwrap()[0].clone();
    assert_eq!(state["items"][0]["src"], format!("lx-preview:{id}/0"));

    overlays.call(0, "close", json!({ "session": id }));
    assert_eq!(*surface.replies.lock().unwrap(), [true]);
    assert_eq!(
        ended(&mut done),
        json!({ "reason": "manual", "lastIndex": 0 })
    );
    assert_eq!(*overlays.closed.lock().unwrap(), 1);
}

#[test]
fn a_timed_item_moves_on_once_it_has_loaded() {
    let overlays = Arc::new(Overlays::default());
    let previews = Previews::new(overlays.clone());
    let items = vec![image(Some(1500)), image(Some(1500))];
    let (id, mut done) = start(&previews, items, PreviewMediaAdvance::Next);
    assert!(overlays.fire_timers().is_empty());

    overlays.call(0, "loaded", json!({ "session": id, "index": 0 }));
    assert_eq!(overlays.fire_timers(), [Duration::from_millis(1500)]);
    let states = overlays.surface(0).states.lock().unwrap().clone();
    assert_eq!(states.last().unwrap()["index"], 1);

    // A report about an item no longer in view changes nothing.
    overlays.call(0, "ended", json!({ "session": id, "index": 0 }));
    overlays.call(0, "loaded", json!({ "session": id, "index": 1 }));
    overlays.fire_timers();
    assert_eq!(
        ended(&mut done),
        json!({ "reason": "completed", "lastIndex": 1 })
    );
}

#[test]
fn a_newer_preview_interrupts_the_one_showing() {
    let overlays = Arc::new(Overlays::default());
    let previews = Previews::new(overlays.clone());
    let (first, mut first_done) = start(&previews, vec![image(None)], PreviewMediaAdvance::Manual);
    let (second, mut second_done) =
        start(&previews, vec![image(None)], PreviewMediaAdvance::Manual);
    assert_eq!(ended(&mut first_done)["reason"], "interrupted");
    assert_eq!(*overlays.closed.lock().unwrap(), 1);

    // The first page, still closing, cannot end the second session.
    overlays.call(0, "close", json!({ "session": first }));
    assert!(second_done.try_recv().is_err());

    previews.end(second, End::Interrupted);
    assert_eq!(ended(&mut second_done)["reason"], "interrupted");
    previews.window_closed(MAIN);
    assert_eq!(*overlays.closed.lock().unwrap(), 2);
}

#[test]
fn only_the_live_sessions_items_resolve() {
    assert!(resolve("lx-preview:1/0").is_err());
    assert!(resolve("/etc/passwd").is_err());
    assert!(!is_source("/tmp/picture.png"));
}

#[test]
fn a_url_in_any_case_is_remote() {
    assert!(super::is_remote("HTTPS://cdn.example.com/a.jpg"));
    assert!(super::is_remote("Http://lan/a.jpg"));
    assert!(!super::is_remote("/Users/me/https:/a.jpg"));
    assert!(!super::is_remote("ht"));
}
