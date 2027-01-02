use super::*;
use lingxia_view::platform::Task;
use lxapp::feedback::{
    FeedbackAnswer as Answer, FeedbackDialog as DialogRequest, FeedbackPosition as Position,
    FeedbackToast as ToastRequest, FeedbackTone as Tone,
};
use serde_json::{Value, json};
use std::time::Instant;
use tokio::sync::oneshot::error::TryRecvError;

const MAIN: WindowId = WindowId(1);
const SIDE: WindowId = WindowId(2);

#[derive(Default)]
struct Surface {
    states: Mutex<Vec<(u64, Value)>>,
    inputs: Mutex<Vec<OverlayInput>>,
    focus: Mutex<Vec<bool>>,
    replies: Mutex<Vec<(String, bool)>>,
    environment: Mutex<Vec<Value>>,
    /// The host keeps a hidden overlay; `shown` records each hide (false) and show (true).
    keeps: bool,
    shown: Mutex<Vec<bool>>,
    /// The lxapp of each item in front, as the layer was told.
    raised_by: Mutex<Vec<String>>,
    /// Each page the layer was told it covers.
    beneath: Mutex<Vec<Option<i64>>>,
    /// The page has not presented a frame yet; `frame` says so until this clears.
    holds_frames: Mutex<bool>,
    /// The state the last frame shows, once frames are held; before, the last one written.
    drawn: Mutex<Option<Value>>,
}

impl Surface {
    /// No frame of the page reaches the screen until [`Self::present`].
    fn hold_frames(&self) {
        *self.drawn.lock().unwrap() = self.last_state();
        *self.holds_frames.lock().unwrap() = true;
    }
    fn present(&self) {
        *self.holds_frames.lock().unwrap() = false;
    }
    fn last_state(&self) -> Option<Value> {
        let states = self.states.lock().unwrap();
        states.last().map(|(_, state)| state.clone())
    }
    fn on_screen(&self) -> Option<Value> {
        if *self.holds_frames.lock().unwrap() {
            return self.drawn.lock().unwrap().clone();
        }
        self.last_state()
    }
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
        let StateWrite::Snapshot { rev, state } = write else {
            panic!("the layer writes snapshots")
        };
        self.0.states.lock().unwrap().push((rev, state));
    }
    fn send(&self, message: ToView) {
        let ToView::Reply { id, outcome } = message else {
            panic!("the layer only replies")
        };
        self.0.replies.lock().unwrap().push((id, outcome.is_ok()));
    }
    fn set_input(&self, input: OverlayInput) {
        self.0.inputs.lock().unwrap().push(input);
    }
    fn set_raised_by(&self, appid: &str) {
        self.0.raised_by.lock().unwrap().push(appid.into());
    }
    fn set_beneath(&self, page: Option<i64>) {
        self.0.beneath.lock().unwrap().push(page);
    }
    fn set_focus(&self, focused: bool) {
        self.0.focus.lock().unwrap().push(focused);
    }
    fn update_environment(&self, update: serde_json::Value) {
        self.0.environment.lock().unwrap().push(update);
    }
    fn automation(
        &self,
        request: serde_json::Value,
        reply: crate::feedback::overlay::OverlayAutomationReply,
    ) {
        if request["op"] == "frame" {
            let presented = (!*self.0.holds_frames.lock().unwrap()).then(epoch_ms);
            let owed = self.0.on_screen() != self.0.last_state();
            return reply(Ok(
                serde_json::json!({ "lastPresentEpochMs": presented, "owed": owed }),
            ));
        }
        if request["css"] == ITEMS {
            let shown = self.0.on_screen().unwrap_or_default();
            let items = ["toast", "dialog"].map(|item| !shown[item].is_null());
            let count = items.into_iter().filter(|shown| *shown).count();
            return reply(Ok(serde_json::json!({ "count": count })));
        }
        reply(Ok(serde_json::json!({ "asked": request })));
    }
    fn keep_hidden(&self) -> bool {
        if self.0.keeps {
            self.0.shown.lock().unwrap().push(false);
        }
        self.0.keeps
    }
    fn show(&self) {
        self.0.shown.lock().unwrap().push(true);
    }
}

#[derive(Default)]
struct Overlays {
    /// appid → window; others show in the main window.
    placement: Mutex<HashMap<String, WindowId>>,
    opened: Mutex<Vec<(WindowId, Arc<Surface>, OverlayLogic)>>,
    closed: Arc<Mutex<u32>>,
    timers: Mutex<Vec<(Duration, Task)>>,
    keeps: bool,
    holds_frames: bool,
}

impl WindowOverlays for Overlays {
    fn window_of(&self, appid: Option<&str>) -> Option<WindowId> {
        let placement = self.placement.lock().unwrap();
        Some(
            appid
                .and_then(|appid| placement.get(appid).copied())
                .unwrap_or(MAIN),
        )
    }
    fn open(
        &self,
        window: WindowId,
        module: &'static str,
        _: crate::feedback::OverlayCover,
        logic: OverlayLogic,
    ) -> Result<Box<dyn OverlaySurface>, String> {
        assert!(std::ptr::eq(module, PAGE));
        let surface = Arc::new(Surface {
            keeps: self.keeps,
            holds_frames: Mutex::new(self.holds_frames),
            ..Surface::default()
        });
        self.opened
            .lock()
            .unwrap()
            .push((window, surface.clone(), logic));
        Ok(Box::new(Handle(surface, self.closed.clone())))
    }
    fn after(&self, delay: Duration, task: Task) {
        self.timers.lock().unwrap().push((delay, task));
    }
}

struct Fixture {
    overlays: Arc<Overlays>,
    feedback: Arc<Feedback>,
}

impl Fixture {
    fn new() -> Self {
        Self::on(Overlays::default())
    }
    /// A host that keeps a hidden overlay for the next item.
    fn keeping() -> Self {
        Self::on(Overlays {
            keeps: true,
            ..Overlays::default()
        })
    }
    fn on(overlays: Overlays) -> Self {
        let overlays = Arc::new(overlays);
        let feedback = Feedback::with_themes(overlays.clone(), themes);
        Self { overlays, feedback }
    }
    fn surface(&self, index: usize) -> Arc<Surface> {
        self.overlays.opened.lock().unwrap()[index].1.clone()
    }
    fn opened(&self) -> usize {
        self.overlays.opened.lock().unwrap().len()
    }
    fn closed(&self) -> u32 {
        *self.overlays.closed.lock().unwrap()
    }
    fn data(&self, index: usize) -> Value {
        self.surface(index)
            .states
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .1
            .clone()
    }
    /// Runs the timers set so far whose delay is `delay`.
    fn fire(&self, delay: Duration) {
        let due: Vec<_> = {
            let mut timers = self.overlays.timers.lock().unwrap();
            let (due, kept) = std::mem::take(&mut *timers)
                .into_iter()
                .partition(|(at, _)| *at == delay);
            *timers = kept;
            due
        };
        for (_, task) in due {
            task();
        }
    }
    fn page(&self, index: usize, messages: Vec<ToLogic>) {
        let logic = self.overlays.opened.lock().unwrap()[index].2.clone();
        logic(messages);
    }
    fn answer(&self, index: usize, key: u64, choice: Value) {
        self.page(
            index,
            vec![ToLogic::Call {
                id: format!("call-{key}"),
                method: "answer".into(),
                params: Some(json!({ "key": key, "choice": choice })),
                sent_us: 0,
            }],
        );
    }
}

/// app.a seeds a green accent and has a font; app.b writes its accent roles; app.solid turns glass
/// off; others have no theme.
fn themes(appid: &str) -> Option<lingxia_theme::Worn> {
    let pack = match appid {
        "app.a" => r##"{"name":"a","version":1,"accent":{"seed":"#0f9d58","derive":true}}"##,
        "app.b" => {
            r##"{"name":"b","version":1,"appearance":{"light":{"accent":"#7a2bd9","canvas":"#000000"},"dark":{"accent":"#b48cff"}}}"##
        }
        "app.solid" => r##"{"name":"solid","version":1,"glass":"solid"}"##,
        _ => return None,
    };
    let font = || lingxia_theme::Font::Files(vec!["/fonts/a.ttf".into()]);
    let fonts = lingxia_theme::Fonts {
        sans: (appid == "app.a").then(font),
        ..Default::default()
    };
    Some(lingxia_theme::Worn::new(
        serde_json::from_str(pack).unwrap(),
        fonts,
    ))
}

fn themes_pushed(surface: &Surface) -> Vec<Value> {
    (surface.environment.lock().unwrap().iter())
        .filter(|update| update["kind"] == "theme")
        .cloned()
        .collect()
}

fn toast(title: &str, duration: Option<u64>) -> ToastRequest {
    ToastRequest {
        title: title.into(),
        tone: Tone::Success,
        loading: false,
        modal: false,
        position: Position::Bottom,
        duration: duration.map(Duration::from_millis),
    }
}

fn confirm(title: &str) -> DialogRequest {
    DialogRequest::Confirm {
        title: title.into(),
        message: String::new(),
        confirm: None,
        cancel: None,
        destructive: false,
    }
}

fn alert(title: &str) -> DialogRequest {
    DialogRequest::Alert {
        title: title.into(),
        message: String::new(),
        confirm: None,
        destructive: false,
    }
}

/// Automation reaches the layer over the app's window while it is open, and nothing after.
#[cfg(feature = "automation")]
#[test]
fn automation_reaches_the_layer_over_the_apps_window_while_it_is_open() {
    let f = Fixture::new();
    assert!(f.feedback.automation("app.a").is_none());
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    let layer = f.feedback.automation("app.a").expect("the open layer");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let tree = runtime.block_on(layer.tree()).unwrap();
    assert_eq!(tree, json!({ "asked": { "op": "tree" } }));
    f.fire(Duration::from_millis(1500));
    f.fire(CLOSE_AFTER);
    assert!(f.feedback.automation("app.a").is_none());
    assert!(
        runtime.block_on(layer.tree()).is_err(),
        "the closed layer is not active"
    );
}

#[test]
fn a_toast_opens_the_layer_passing_input_through_and_closes_it_after_its_time() {
    let f = Fixture::new();
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    assert_eq!(f.opened(), 1);
    let surface = f.surface(0);
    assert_eq!(
        f.data(0),
        json!({"toast": {"key": 1, "title": "Saved", "tone": "success", "loading": false, "position": "bottom"}, "dialog": null})
    );
    assert_eq!(*surface.inputs.lock().unwrap(), [OverlayInput::PassThrough]);
    assert_eq!(*surface.focus.lock().unwrap(), [false]);

    f.fire(Duration::from_millis(1500));
    assert_eq!(f.data(0)["toast"], Value::Null);
    assert_eq!(f.closed(), 0, "the toast leaves before the surface does");
    f.fire(CLOSE_AFTER);
    assert_eq!(f.closed(), 1);

    f.feedback.toast("app.a", toast("Again", None)).unwrap();
    assert_eq!(f.opened(), 2, "the next item opens a fresh layer");
}

#[test]
fn a_notice_of_the_browser_leaves_a_toast_the_app_relies_on() {
    let request = |modal, duration| ToastRequest {
        modal,
        ..toast("Working", duration)
    };
    for (request, kept) in [
        (request(true, Some(5000)), true),
        (request(false, None), true),
        (request(false, Some(5000)), false),
    ] {
        let mut model = WindowFeedback::default();
        assert!(model.toast("app.a", request).is_some());
        let mut notice = |host: &str| {
            let shown = model.toast(host, toast("Downloaded", Some(2000)));
            assert_eq!(shown.is_none(), kept);
        };
        notice("");
        #[cfg(feature = "browser-runtime")]
        notice(lingxia_browser::BUILTIN_BROWSER_APPID);
        assert!(model.toast("app.a", toast("Done", None)).is_some());
    }
}

#[test]
fn a_modal_toast_blocks_input_without_taking_focus_until_it_goes() {
    let f = Fixture::new();
    let modal = ToastRequest {
        modal: true,
        ..toast("Saving", None)
    };
    f.feedback.toast("app.a", modal).unwrap();
    let surface = f.surface(0);
    assert_eq!(*surface.inputs.lock().unwrap(), [OverlayInput::Block]);
    assert_eq!(*surface.focus.lock().unwrap(), [false]);

    f.feedback.hide_toast("app.a");
    assert_eq!(
        surface.inputs.lock().unwrap().last(),
        Some(&OverlayInput::PassThrough)
    );
}

#[test]
fn the_layer_takes_the_products_contrast_when_it_opens_and_when_it_changes() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    let surface = f.surface(0);
    let pushed = |surface: &Surface| surface.environment.lock().unwrap().clone();
    let contrast = |surface: &Surface| {
        (pushed(surface).into_iter())
            .filter(|update| update["kind"] == "contrast")
            .count()
    };
    assert_eq!(
        pushed(&surface)[0]["kind"],
        "contrast",
        "first, with the open"
    );
    assert_eq!(contrast(&surface), 1);
    f.feedback.contrast_changed();
    assert_eq!(contrast(&surface), 2, "an open layer takes the change");
}

#[test]
fn the_layer_hears_which_lxapp_raised_the_item_in_front() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    let _answer = (f.feedback.dialog("app.b", "en-US", confirm("Delete?"))).unwrap();
    f.feedback.dismiss("app.b");
    assert_eq!(
        *f.surface(0).raised_by.lock().unwrap(),
        ["app.a", "app.b", "app.a"]
    );
}

#[test]
fn a_theme_change_refreshes_the_front_item() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    f.feedback.theme_changed();
    let pushed = themes_pushed(&f.surface(0));
    assert_eq!(pushed.len(), 2);
    assert_ne!(pushed[0]["revision"], pushed[1]["revision"]);
}

#[test]
fn an_lxapp_that_turned_glass_off_gets_no_glass_sheet() {
    let f = Fixture::new();
    f.feedback.toast("app.solid", toast("Saved", None)).unwrap();
    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    let pushed = themes_pushed(&f.surface(0));
    let mode = |push: &Value| push["pack"]["glass"].clone();
    assert_eq!(mode(&pushed[0]), "solid");
    assert_eq!(mode(&pushed[1]), Value::Null);
}

#[test]
fn the_front_item_draws_in_its_lxapps_accent_over_the_default_theme() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    let surface = f.surface(0);
    let first = themes_pushed(&surface);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["pack"]["accent"]["seed"], "#0f9d58");
    assert_eq!(
        first[0]["pack"]["name"], "lingxia-default",
        "only the accent is the app's"
    );
    f.feedback.toast("app.a", toast("Again", None)).unwrap();
    assert_eq!(themes_pushed(&surface).len(), 1, "same lxapp, no push");

    let _reply = f
        .feedback
        .dialog("app.b", "en-US", confirm("Delete?"))
        .unwrap();
    let pushed = themes_pushed(&surface);
    let b = &pushed.last().unwrap()["pack"];
    assert_eq!(pushed.len(), 2);
    assert_eq!(b["appearance"]["light"]["accent"], "#7a2bd9");
    assert_eq!(b["appearance"]["dark"]["accent"], "#b48cff");
    assert_eq!(
        b["accent"],
        Value::Null,
        "written roles are not fought by a seed"
    );
    assert_eq!(
        b["appearance"]["light"]["canvas"], "#f6f7fb",
        "surfaces stay the host's"
    );
    let revisions: Vec<_> = pushed.iter().map(|p| p["revision"].as_u64()).collect();
    assert!(revisions[1] > revisions[0]);

    f.feedback.dismiss("app.b");
    f.feedback.toast("app.c", toast("Plain", None)).unwrap();
    let pushed = themes_pushed(&surface);
    assert_eq!(
        pushed.last().unwrap()["pack"]["accent"]["seed"],
        "#365cdd",
        "an lxapp without a theme gets the default accent back"
    );
}

#[test]
fn a_toasts_time_starts_at_its_first_frame() {
    let f = Fixture::on(Overlays {
        holds_frames: true,
        ..Overlays::default()
    });
    f.feedback
        .toast("app.a", toast("Saved", Some(600)))
        .unwrap();
    f.fire(PRESENT_POLL);
    f.fire(Duration::from_millis(600));
    assert_eq!(
        f.data(0)["toast"]["title"],
        "Saved",
        "unseen, its time has not started"
    );

    *f.surface(0).holds_frames.lock().unwrap() = false;
    f.fire(PRESENT_POLL);
    assert_eq!(f.data(0)["toast"]["title"], "Saved");
    f.fire(Duration::from_millis(600));
    assert_eq!(f.data(0)["toast"], Value::Null);
}

#[test]
fn a_new_toast_replaces_the_old_and_the_old_timer_leaves_it_alone() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("1/2", Some(1000))).unwrap();
    f.feedback.toast("app.a", toast("2/2", Some(2000))).unwrap();
    assert_eq!(f.opened(), 1);
    f.fire(Duration::from_millis(1000));
    assert_eq!(f.data(0)["toast"]["title"], "2/2");
    f.feedback.hide_toast("app.b");
    assert_eq!(
        f.data(0)["toast"]["title"],
        "2/2",
        "another lxapp's hideToast"
    );
    f.feedback.hide_toast("app.a");
    assert_eq!(f.data(0)["toast"], Value::Null);
}

#[test]
fn dialogs_show_one_at_a_time_and_take_input_and_focus_while_shown() {
    let f = Fixture::new();
    let mut first = f
        .feedback
        .dialog("app.a", "en-US", confirm("Delete?"))
        .unwrap();
    let mut second = f.feedback.dialog("app.a", "en-US", alert("Done")).unwrap();
    let surface = f.surface(0);
    assert_eq!(f.data(0)["dialog"]["title"], "Delete?");
    assert_eq!(
        surface.inputs.lock().unwrap().last(),
        Some(&OverlayInput::Block)
    );
    assert_eq!(surface.focus.lock().unwrap().last(), Some(&true));

    f.answer(0, 2, json!("confirm"));
    assert_eq!(
        f.data(0)["dialog"]["key"],
        1,
        "only the dialog shown answers"
    );
    assert_eq!(first.try_recv(), Err(TryRecvError::Empty));

    f.answer(0, 1, json!("confirm"));
    assert_eq!(first.try_recv(), Ok(Answer::Confirmed));
    assert_eq!(f.data(0)["dialog"]["kind"], "alert");
    assert_eq!(f.data(0)["dialog"]["confirm"], "OK");

    f.answer(0, 2, json!("cancel"));
    assert_eq!(
        second.try_recv(),
        Ok(Answer::Confirmed),
        "an alert has one answer"
    );
    assert_eq!(
        surface.inputs.lock().unwrap().last(),
        Some(&OverlayInput::PassThrough)
    );
    assert_eq!(surface.focus.lock().unwrap().last(), Some(&false));
    assert_eq!(
        *surface.replies.lock().unwrap(),
        [
            (String::from("call-2"), true),
            (String::from("call-1"), true),
            (String::from("call-2"), true)
        ]
    );
    f.fire(CLOSE_AFTER);
    assert_eq!(f.closed(), 1);
}

#[test]
fn an_action_sheet_answers_the_item_chosen_or_cancelled() {
    let f = Fixture::new();
    let sheet = |items: &[&str]| DialogRequest::Sheet {
        items: items.iter().map(|item| item.to_string()).collect(),
        destructive: false,
    };
    let mut chosen = f
        .feedback
        .dialog("app.a", "en-US", sheet(&["Copy", "Share"]))
        .unwrap();
    let mut cancelled = f
        .feedback
        .dialog("app.a", "en-US", sheet(&["Copy"]))
        .unwrap();
    let mut outside = f
        .feedback
        .dialog("app.a", "en-US", sheet(&["Copy"]))
        .unwrap();
    assert_eq!(f.data(0)["dialog"]["label"], "Actions");
    let covers = f.overlays.opened.lock().unwrap()[0]
        .1
        .beneath
        .lock()
        .unwrap()
        .clone();
    assert_eq!(
        covers.last(),
        Some(&None),
        "no GPU page: its glass is solid"
    );
    f.answer(0, 1, json!(1));
    f.answer(0, 2, json!("cancel"));
    f.answer(0, 3, json!(5));
    assert_eq!(chosen.try_recv(), Ok(Answer::Chose(1)));
    assert_eq!(cancelled.try_recv(), Ok(Answer::Cancelled));
    assert_eq!(outside.try_recv(), Ok(Answer::Cancelled));
}

#[test]
fn a_malformed_answer_is_refused_and_changes_nothing() {
    let f = Fixture::new();
    let mut shown = f.feedback.dialog("app.a", "en-US", confirm("Go?")).unwrap();
    let writes = f.surface(0).states.lock().unwrap().len();
    f.page(
        0,
        vec![ToLogic::Call {
            id: "bad".into(),
            method: "answer".into(),
            params: Some(json!({"key": 1})),
            sent_us: 0,
        }],
    );
    assert_eq!(
        *f.surface(0).replies.lock().unwrap(),
        [(String::from("bad"), false)]
    );
    assert_eq!(f.surface(0).states.lock().unwrap().len(), writes);
    assert_eq!(shown.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn default_words_follow_each_callers_page_language() {
    let f = Fixture::new();
    let _zh = f
        .feedback
        .dialog("app.zh", "zh-CN", confirm("删除?"))
        .unwrap();
    let _en = f
        .feedback
        .dialog("app.en", "en-US", confirm("Delete?"))
        .unwrap();
    assert_eq!(f.data(0)["dialog"]["cancel"], "取消");
    assert_eq!(f.data(0)["dialog"]["confirm"], "确定");
    f.answer(0, 1, json!("cancel"));
    assert_eq!(f.data(0)["dialog"]["cancel"], "Cancel");
    assert_eq!(f.data(0)["dialog"]["confirm"], "Confirm");
}

#[test]
fn dismiss_settles_only_the_callers_dialogs_shown_or_queued() {
    let f = Fixture::new();
    let mut a1 = f.feedback.dialog("app.a", "en-US", confirm("a1")).unwrap();
    let mut b1 = f.feedback.dialog("app.b", "en-US", confirm("b1")).unwrap();
    let mut a2 = f.feedback.dialog("app.a", "en-US", alert("a2")).unwrap();
    f.feedback.dismiss("app.a");
    assert_eq!(a1.try_recv(), Ok(Answer::Cancelled));
    assert_eq!(
        a2.try_recv(),
        Ok(Answer::Confirmed),
        "an alert has one answer"
    );
    assert_eq!(b1.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(f.data(0)["dialog"]["title"], "b1");
}

#[test]
fn a_closed_lxapp_takes_its_toast_and_dialogs_with_it() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("a", None)).unwrap();
    let mut a = f.feedback.dialog("app.a", "en-US", confirm("a")).unwrap();
    f.feedback.forget("app.a");
    assert_eq!(a.try_recv(), Ok(Answer::Cancelled));
    assert_eq!(f.data(0), json!({"toast": null, "dialog": null}));
    f.fire(CLOSE_AFTER);
    assert_eq!(f.closed(), 1);
}

#[test]
fn each_window_has_its_own_layer_and_a_closed_window_settles_its_own() {
    let f = Fixture::new();
    f.overlays
        .placement
        .lock()
        .unwrap()
        .insert("app.side".into(), SIDE);
    let mut main = f
        .feedback
        .dialog("app.main", "en-US", confirm("main"))
        .unwrap();
    let mut side = f
        .feedback
        .dialog("app.side", "en-US", confirm("side"))
        .unwrap();
    assert_eq!(f.opened(), 2);
    assert_eq!(f.overlays.opened.lock().unwrap()[1].0, SIDE);
    f.feedback.window_closed(SIDE);
    assert_eq!(side.try_recv(), Ok(Answer::Cancelled));
    assert_eq!(main.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(f.closed(), 1);
}

#[test]
fn a_reconnected_page_gets_the_layer_again() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    let before = f.surface(0).states.lock().unwrap().len();
    f.page(0, vec![ToLogic::Connected]);
    let surface = f.surface(0);
    let states = surface.states.lock().unwrap();
    assert_eq!(states.len(), before + 1);
    assert!(states[before].0 > states[before - 1].0, "a newer revision");
    assert_eq!(states[before].1, states[before - 1].1);
}

#[test]
fn a_layer_that_got_a_new_item_while_closing_stays_open() {
    let f = Fixture::new();
    f.feedback.toast("app.a", toast("one", Some(100))).unwrap();
    f.fire(Duration::from_millis(100));
    f.feedback.toast("app.a", toast("two", None)).unwrap();
    f.fire(CLOSE_AFTER);
    assert_eq!(f.closed(), 0);
    assert_eq!(f.data(0)["toast"]["title"], "two");
}

fn snapshot(state: Value) -> StateWrite {
    StateWrite::Snapshot { rev: 1, state }
}

/// The built page draws the layer's data and answers through `answer`.
#[test]
fn the_built_page_draws_a_dialog_and_answers_its_buttons() {
    use lingxia_view::ViewSession;
    let started = Instant::now();
    let mut page = ViewSession::new_with_logic(PAGE, true).unwrap();
    page.begin_bridge().unwrap();
    page.write_state(snapshot(json!({
        "toast": {"key": 1, "title": "Saved", "tone": "success", "loading": false, "position": "bottom"},
        "dialog": null,
    })))
    .unwrap();
    let frame = page.layout(390, 844, 3.0).unwrap();
    // A debug-build proxy for the first-toast budget; the phone number comes from the device.
    eprintln!(
        "feedback page: first toast frame in {:?}",
        started.elapsed()
    );
    let toast = frame.nodes.iter().find(|node| node.test_id == "lx-toast");
    assert!(toast.is_some(), "the toast is drawn");
    // Over a window, only the toast covers it: the corner shows the window beneath.
    let mut clear = frame.clone();
    clear.set_see_through();
    let pixels = clear.rasterize().unwrap().pixels;
    assert_eq!(
        pixels.data_as_u8_slice()[..4],
        [0, 0, 0, 0],
        "the corner is clear"
    );
    assert!(
        frame
            .nodes
            .iter()
            .any(|node| node.live_region.as_deref() == Some("polite"))
    );

    let mut page = ViewSession::new_with_logic(PAGE, true).unwrap();
    page.begin_bridge().unwrap();
    page.write_state(snapshot(json!({
        "toast": null,
        "dialog": {"key": 7, "kind": "confirm", "title": "删除?", "message": "", "confirm": "确定", "cancel": "取消", "destructive": false},
    })))
    .unwrap();
    let frame = page.layout(390, 844, 3.0).unwrap();
    let texts: Vec<_> = frame.nodes.iter().map(|node| node.text.as_str()).collect();
    assert!(
        texts.contains(&"取消") && texts.contains(&"确定"),
        "{texts:?}"
    );
    let confirm = frame
        .nodes
        .iter()
        .find(|node| node.test_id == "lx-modal-confirm")
        .and_then(|node| node.on_click)
        .expect("the confirm button is clickable");
    assert!(page.click(page.generation(), confirm).unwrap());
    let calls = page.take_action_requests().unwrap();
    let answer = calls.iter().find_map(|call| match call {
        ToLogic::Call { method, params, .. } if method == "answer" => params.clone(),
        _ => None,
    });
    assert_eq!(answer, Some(json!({"key": 7, "choice": "confirm"})));
}

/// On a phone the built sheet answers the item tapped, and its Cancel row answers a cancel.
#[test]
fn the_built_page_draws_a_sheet_and_answers_its_rows() {
    use lingxia_view::ViewSession;
    let answer = |test_id: &str| {
        let mut page = ViewSession::new_with_logic(PAGE, true).unwrap();
        page.begin_bridge().unwrap();
        page.write_state(snapshot(json!({
            "toast": null,
            "dialog": {"key": 3, "kind": "sheet", "items": ["Copy", "Share"], "cancel": "Cancel", "label": "Actions", "destructive": false},
        })))
        .unwrap();
        let frame = page.layout(390, 844, 3.0).unwrap();
        let row = frame
            .nodes
            .iter()
            .find(|node| node.test_id == test_id)
            .and_then(|node| node.on_click)
            .unwrap_or_else(|| panic!("{test_id} is clickable"));
        assert!(page.click(page.generation(), row).unwrap());
        page.layout(390, 844, 3.0).unwrap();
        let calls = page.take_action_requests().unwrap();
        calls.iter().find_map(|call| match call {
            ToLogic::Call { method, params, .. } if method == "answer" => params.clone(),
            _ => None,
        })
    };
    assert_eq!(
        answer("lx-action-sheet-item-1"),
        Some(json!({"key": 3, "choice": 1}))
    );
    assert_eq!(
        answer("lx-action-sheet-cancel"),
        Some(json!({"key": 3, "choice": "cancel"}))
    );
}

#[test]
fn an_emptied_layer_hides_and_the_next_item_shows_it_again_without_a_new_surface() {
    let f = Fixture::keeping();
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    f.fire(Duration::from_millis(1500));
    f.fire(CLOSE_AFTER);
    assert_eq!((f.opened(), f.closed()), (1, 0), "kept, not closed");
    assert_eq!(*f.surface(0).shown.lock().unwrap(), [false]);
    #[cfg(feature = "automation")]
    assert!(
        f.feedback.automation("app.a").is_none(),
        "a hidden layer is not open"
    );

    f.feedback.toast("app.a", toast("Again", None)).unwrap();
    assert_eq!(f.opened(), 1, "the kept surface shows it");
    assert_eq!(*f.surface(0).shown.lock().unwrap(), [false, true]);
    assert_eq!(f.data(0)["toast"]["title"], "Again");
}

#[test]
fn a_kept_layer_holds_no_fonts_and_takes_the_theme_of_its_time_when_shown_again() {
    let f = Fixture::keeping();
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    f.fire(Duration::from_millis(1500));
    f.fire(CLOSE_AFTER);
    let surface = f.surface(0);
    f.feedback.theme_changed();
    let fonts = || -> Vec<Value> {
        (themes_pushed(&surface).iter())
            .map(|push| push["fonts"].clone())
            .collect()
    };
    let (worn, none) = (json!({ "sans": ["/fonts/a.ttf"] }), json!({}));
    assert_eq!(
        fonts(),
        [worn.clone(), none.clone()],
        "hidden, it takes no other"
    );
    f.feedback.toast("app.a", toast("Again", None)).unwrap();
    assert_eq!(fonts(), [worn.clone(), none, worn]);
    let revisions: Vec<u64> = (themes_pushed(&surface).iter())
        .map(|push| push["revision"].as_u64().unwrap())
        .collect();
    assert!(revisions.is_sorted_by(|a, b| a < b), "{revisions:?}");
}

/// On a slow renderer the answered dialog is still the last frame when its exit would be over:
/// a layer hidden then comes back showing it, and the next dialog's press lands on it.
#[test]
fn a_kept_layer_never_comes_back_showing_the_answered_dialog() {
    let f = Fixture::keeping();
    let _first = f
        .feedback
        .dialog("app.a", "en-US", confirm("Delete?"))
        .unwrap();
    let surface = f.surface(0);
    surface.hold_frames();
    f.answer(0, 1, json!("cancel"));
    f.fire(CLOSE_AFTER);
    f.fire(PRESENT_POLL);
    assert!(
        surface.shown.lock().unwrap().is_empty(),
        "not hidden while the dialog is on the screen"
    );

    surface.present();
    f.fire(PRESENT_POLL);
    assert_eq!(*surface.shown.lock().unwrap(), [false]);
    let _second = f
        .feedback
        .dialog("app.a", "en-US", confirm("Again?"))
        .unwrap();
    assert_eq!(*surface.shown.lock().unwrap(), [false, true]);
    assert_eq!((f.opened(), f.closed()), (1, 0), "the kept surface");
}

#[test]
fn a_dialog_asked_before_the_last_one_left_the_screen_keeps_the_layer_up() {
    let f = Fixture::keeping();
    let _first = f
        .feedback
        .dialog("app.a", "en-US", confirm("Delete?"))
        .unwrap();
    let surface = f.surface(0);
    surface.hold_frames();
    f.answer(0, 1, json!("cancel"));
    f.fire(CLOSE_AFTER);
    let _second = f
        .feedback
        .dialog("app.a", "en-US", confirm("Again?"))
        .unwrap();
    surface.present();
    f.fire(PRESENT_POLL);
    assert!(surface.shown.lock().unwrap().is_empty());
    assert_eq!(f.data(0)["dialog"]["title"], "Again?");
}

#[test]
fn a_layer_that_never_draws_its_empty_state_closes_instead_of_being_kept() {
    let f = Fixture::keeping();
    let _first = f
        .feedback
        .dialog("app.a", "en-US", confirm("Delete?"))
        .unwrap();
    f.surface(0).hold_frames();
    f.answer(0, 1, json!("cancel"));
    let generation = f.feedback.windows.lock().unwrap()[&MAIN].generation;
    f.feedback
        .close_when_drawn(MAIN, generation, Instant::now());
    assert_eq!(f.closed(), 1);
    assert!(f.surface(0).shown.lock().unwrap().is_empty());
}

/// The layer waits for its page's items to leave the frame, so it must know each of them.
#[test]
fn every_item_of_the_built_page_is_one_the_layer_waits_for() {
    use lingxia_view::ViewSession;
    let toast = json!({"key": 1, "title": "Saved", "tone": "success", "loading": false, "position": "bottom"});
    let modal = json!({"key": 2, "kind": "confirm", "title": "Go?", "message": "", "confirm": "OK", "cancel": "Cancel", "destructive": false});
    let sheet = json!({"key": 3, "kind": "sheet", "items": ["Copy"], "cancel": "Cancel", "label": "Actions", "destructive": false});
    for (toast, dialog) in [
        (toast, Value::Null),
        (Value::Null, modal),
        (Value::Null, sheet),
    ] {
        let mut page = ViewSession::new_with_logic(PAGE, true).unwrap();
        page.begin_bridge().unwrap();
        let state = json!({"toast": toast, "dialog": dialog});
        page.write_state(snapshot(state.clone())).unwrap();
        let frame = page.layout(390, 844, 3.0).unwrap();
        assert!(
            frame
                .nodes
                .iter()
                .any(|node| !node.test_id.is_empty()
                    && ITEMS.contains(&format!("\"{}\"", node.test_id))),
            "{state}"
        );
    }
}

#[test]
fn a_prewarmed_layer_waits_hidden_and_the_first_toast_shows_it() {
    let f = Fixture::keeping();
    f.feedback.prewarm("app.a", 1);
    f.feedback.prewarm("app.a", 1);
    assert_eq!(f.opened(), 1, "one layer per window");
    assert_eq!(*f.surface(0).shown.lock().unwrap(), [false]);

    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    assert_eq!(f.opened(), 1, "the first toast takes the warm layer");
    assert_eq!(*f.surface(0).shown.lock().unwrap(), [false, true]);
    assert_eq!(f.data(0)["toast"]["title"], "Saved");
}

#[test]
fn foreground_restores_only_the_hidden_layer_released_on_background() {
    let f = Fixture::keeping();
    f.feedback.restore_hidden(Some("app.a"));
    assert_eq!(f.opened(), 0, "startup owns the initial prewarm");
    f.feedback.prewarm("app.a", 1);
    f.feedback.release_layers(Some(MAIN));
    f.feedback.release_layers(Some(MAIN));
    assert_eq!(f.closed(), 1);
    f.feedback.restore_hidden(Some("app.a"));
    f.feedback.restore_hidden(Some("app.a"));
    assert_eq!(f.opened(), 2);
    assert_eq!(*f.surface(1).shown.lock().unwrap(), [false]);

    f.feedback.toast("app.a", toast("Saved", None)).unwrap();
    assert_eq!(*f.surface(1).shown.lock().unwrap(), [false, true]);
    f.feedback.release_layers(Some(MAIN));
    f.feedback.hide_toast("app.a");
    f.fire(CLOSE_AFTER);
    assert_eq!(f.closed(), 2, "the busy layer closed after its exit");
    f.feedback.restore_hidden(Some("app.a"));
    assert_eq!(f.opened(), 2, "a busy layer was not prewarmed");
}

#[test]
fn pressure_or_window_loss_cancels_a_pending_prewarm() {
    for reason in ["pressure", "closed", "moved", "not ready"] {
        let f = Fixture::keeping();
        f.feedback.prewarm("app.a", 1);
        f.feedback.release_layers(Some(MAIN));
        match reason {
            "pressure" => f.feedback.release(),
            "closed" => f.feedback.window_closed(MAIN),
            "moved" => {
                let mut placement = f.overlays.placement.lock().unwrap();
                placement.insert("app.a".into(), SIDE);
            }
            _ => f.feedback.restore_hidden(None),
        }
        f.feedback.restore_hidden(Some("app.a"));
        assert_eq!(f.opened(), 1, "{reason}");
    }
}

#[test]
fn a_host_that_cannot_keep_a_layer_hidden_opens_none_ahead() {
    let f = Fixture::new();
    f.feedback.prewarm("app.a", 1);
    assert_eq!(
        (f.opened(), f.closed()),
        (1, 1),
        "opened and dropped at once"
    );
}

#[test]
fn release_closes_a_kept_layer_and_the_next_item_opens_a_new_one() {
    let f = Fixture::keeping();
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    f.fire(Duration::from_millis(1500));
    f.fire(CLOSE_AFTER);
    f.feedback.release();
    assert_eq!(f.closed(), 1);

    f.feedback.toast("app.a", toast("Again", None)).unwrap();
    assert_eq!(f.opened(), 2);
}

#[test]
fn a_layer_released_while_it_shows_closes_once_it_empties() {
    let f = Fixture::keeping();
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    f.feedback.release();
    assert_eq!(f.closed(), 0, "the toast stays for its time");
    f.fire(Duration::from_millis(1500));
    f.fire(CLOSE_AFTER);
    assert_eq!(f.closed(), 1, "closed, not kept");
    assert!(f.surface(0).shown.lock().unwrap().is_empty());
}

#[test]
fn a_hidden_layer_stays_hidden_through_changes_that_add_nothing() {
    let f = Fixture::keeping();
    f.feedback
        .toast("app.a", toast("Saved", Some(1500)))
        .unwrap();
    f.fire(Duration::from_millis(1500));
    f.fire(CLOSE_AFTER);
    f.feedback.hide_toast("app.a");
    f.feedback.dismiss("app.a");
    f.fire(CLOSE_AFTER);
    assert_eq!(*f.surface(0).shown.lock().unwrap(), [false]);
    assert_eq!(f.closed(), 0);
}
