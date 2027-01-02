//! The window feedback layer: `lx.ui.toast` and its dialogs, one GPU View page per window on the
//! platform's window overlay surface. It opens with the first item and hides after the last,
//! kept for the next until the app goes to the background or memory runs low.
// Each platform installs it as it gains the overlay surface.
#![allow(dead_code)]
#[cfg(target_os = "android")]
use lingxia_view_android::lingxia_view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
use lingxia_view_apple::lingxia_view;
#[cfg(target_env = "ohos")]
use lingxia_view_harmony::lingxia_view;
#[cfg(windows)]
use lingxia_view_windows::lingxia_view;

mod model;
pub(crate) mod overlay;
#[cfg(test)]
mod tests;
mod words;

use lingxia_theme::Worn;
use lingxia_view::platform::Task;
use lingxia_view::session::logic::{BridgeError, ToLogic, ToView};
use lingxia_view::session::state::StateWrite;
use lxapp::feedback::{FeedbackAnswer, FeedbackDialog, FeedbackLayer, FeedbackToast};
use model::{Choice, WindowFeedback};
pub(crate) use overlay::{
    OverlayAutomationReply, OverlayCover, OverlayInput, OverlayLogic, OverlaySurface, WindowId,
    WindowOverlays,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use words::Words;

/// The built feedback page (`crates/lingxia/feedback`, `node crates/lingxia/feedback/build.mjs`).
static PAGE: &str = include_str!("page.js");
/// Longer than the page's exit transition, so the last item leaves before the surface does.
const CLOSE_AFTER: Duration = Duration::from_millis(400);
/// The page's items: while its last frame shows one, a hidden layer would come back with it.
const ITEMS: &str =
    r#"[data-testid="lx-toast"], [data-testid="lx-modal"], [data-testid="lx-action-sheet"]"#;
/// How long a frame is waited for: a toast's first before its duration starts anyway, and an
/// emptied layer's before it closes instead of being kept.
const PRESENT_WAIT: Duration = Duration::from_secs(3);
const PRESENT_POLL: Duration = Duration::from_millis(32);
/// A home window not shown yet is looked for this often, this many times, before the layer
/// opens with the first item instead.
const PREWARM_RETRY: Duration = Duration::from_millis(250);
const PREWARM_TRIES: u32 = 20;

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The platform hands over its overlays once, at startup; Logic reaches the layer through lxapp.
/// The platform keeps the layer to report closed windows.
pub(crate) fn install(overlays: Arc<dyn WindowOverlays>) -> Arc<Feedback> {
    let feedback = Feedback::new(overlays);
    lxapp::feedback::register_feedback_layer(Box::new(Installed(feedback.clone())));
    feedback
}

struct Installed(Arc<Feedback>);

impl FeedbackLayer for Installed {
    fn toast(&self, appid: &str, toast: FeedbackToast) -> Result<(), String> {
        self.0.toast(appid, toast)
    }
    fn prewarm(&self, appid: &str) {
        self.0.prewarm(appid, PREWARM_TRIES)
    }
    fn hide_toast(&self, appid: &str) {
        self.0.hide_toast(appid)
    }
    fn dialog(
        &self,
        appid: &str,
        language: &str,
        dialog: FeedbackDialog,
    ) -> Result<oneshot::Receiver<FeedbackAnswer>, String> {
        self.0.dialog(appid, language, dialog)
    }
    fn dismiss(&self, appid: &str) {
        self.0.dismiss(appid)
    }
    fn forget(&self, appid: &str) {
        self.0.forget(appid)
    }
    fn page_shown(&self, appid: &str) {
        self.0.page_shown(appid)
    }
    fn contrast_changed(&self) {
        self.0.contrast_changed()
    }
    fn theme_changed(&self) {
        crate::preview::theme_changed();
        self.0.theme_changed()
    }
    #[cfg(feature = "automation")]
    fn automation(
        &self,
        appid: &str,
    ) -> Option<Arc<dyn lingxia_automation::gpu::GpuPageAutomation>> {
        // A media preview covers the window above this layer.
        if let Some(preview) = crate::preview::automation(appid) {
            return Some(preview);
        }
        self.0.automation(appid)
    }
    fn state(&self, appid: &str) -> serde_json::Value {
        #[allow(unused_mut)]
        let mut state = self.0.state(appid);
        #[cfg(feature = "automation")]
        if crate::preview::automation(appid).is_some() {
            state["preview"] = true.into();
            state["focused"] = true.into();
            state["blocksInput"] = true.into();
        }
        state
    }
}

#[cfg(feature = "automation")]
impl crate::gpu_page::automation::Automated for dyn OverlaySurface {
    fn automation(&self, request: serde_json::Value, reply: crate::gpu_page::AutomationReply) {
        OverlaySurface::automation(self, request, reply)
    }
}

pub(crate) struct Feedback {
    overlays: Arc<dyn WindowOverlays>,
    /// The theme an lxapp wears.
    themes: fn(&str) -> Option<Worn>,
    windows: Mutex<HashMap<WindowId, Layer>>,
    /// A hidden layer discarded on background, unless pressure or window loss intervened.
    warm_on_return: Mutex<Option<WindowId>>,
    me: Weak<Feedback>,
}

#[derive(Default)]
struct Layer {
    model: WindowFeedback,
    surface: Option<Arc<dyn OverlaySurface>>,
    revision: u64,
    /// Bumped on every change, so a close scheduled before it does nothing.
    generation: u64,
    /// The lxapp whose accent the page has, and the theme push's revision.
    accent: Option<String>,
    theme_revision: u64,
    /// Kept by the host while empty; shown again by the next item.
    hidden: bool,
    /// Released while it showed: it closes, not hides, once empty.
    release_when_idle: bool,
}

/// Surface calls collected under the lock and made after it.
enum Call {
    State(u64, serde_json::Value),
    Input(OverlayInput),
    Focus(bool),
    Reply(String, Result<serde_json::Value, BridgeError>),
}

impl Feedback {
    pub(crate) fn new(overlays: Arc<dyn WindowOverlays>) -> Arc<Self> {
        Self::with_themes(overlays, lxapp::theme_for)
    }

    fn with_themes(
        overlays: Arc<dyn WindowOverlays>,
        themes: fn(&str) -> Option<Worn>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            overlays,
            themes,
            windows: Mutex::default(),
            warm_on_return: Mutex::default(),
            me: me.clone(),
        })
    }

    fn window(&self, appid: &str) -> Result<WindowId, String> {
        self.overlays
            .window_of(Some(appid))
            .ok_or_else(|| format!("no window shows {appid}"))
    }

    /// Shows `request` over `appid`'s window, replacing the toast showing there.
    pub(crate) fn toast(&self, appid: &str, request: FeedbackToast) -> Result<(), String> {
        let window = self.window(appid)?;
        let duration = request.duration;
        let key = self.change(window, true, |model| model.toast(appid, request))?;
        if let (Some(key), Some(duration)) = (key, duration) {
            // The duration runs from the toast's first frame: a layer that opens slowly (its
            // first use in a session) must not spend it before the toast is seen.
            let me = self.me.clone();
            let start: Task = Box::new(move || {
                let Some(me) = me.upgrade() else {
                    return;
                };
                let hide = me.me.clone();
                me.overlays.after(
                    duration,
                    Box::new(move || {
                        if let Some(me) = hide.upgrade() {
                            let _ = me.change(window, false, |model| {
                                model.hide_toast(None, Some(key)).then_some(())
                            });
                        }
                    }),
                );
            });
            self.when_presented(window, epoch_ms(), Instant::now() + PRESENT_WAIT, start);
        }
        Ok(())
    }

    /// Opens the layer over `appid`'s window and keeps it hidden for the first item; nothing
    /// where it is open already or the host cannot keep a hidden layer. A window not shown yet
    /// (a desktop reveals it after the home's first frame) is waited for `tries` times.
    pub(crate) fn prewarm(&self, appid: &str, tries: u32) {
        let Ok(window) = self.window(appid) else {
            if tries <= 1 {
                log::info!("feedback layer not opened ahead: {appid} shows in no window yet");
            } else {
                let me = self.me.clone();
                let appid = appid.to_string();
                self.overlays.after(
                    PREWARM_RETRY,
                    Box::new(move || {
                        if let Some(me) = me.upgrade() {
                            me.prewarm(&appid, tries - 1);
                        }
                    }),
                );
            }
            return;
        };
        if self.windows.lock().unwrap().contains_key(&window) {
            return;
        }
        if self.change(window, true, |_| None::<()>).is_err() {
            return;
        }
        let mut windows = self.windows.lock().unwrap();
        let Some(layer) = windows.get_mut(&window) else {
            return;
        };
        if !layer.model.is_empty() || layer.hidden {
            return;
        }
        if layer
            .surface
            .as_ref()
            .is_some_and(|surface| surface.keep_hidden())
        {
            layer.hidden = true;
            log::info!("feedback layer opened hidden over {appid}'s window");
        } else {
            let layer = windows.remove(&window);
            drop(windows);
            drop(layer);
        }
    }

    /// Runs `then` once `window`'s layer presented a frame at or after `since_ms`, or by
    /// `deadline` when it cannot say.
    fn when_presented(&self, window: WindowId, since_ms: u64, deadline: Instant, then: Task) {
        let surface =
            (self.windows.lock().unwrap().get(&window)).and_then(|layer| layer.surface.clone());
        let Some(surface) = surface else {
            return then();
        };
        let me = self.me.clone();
        surface.automation(
            serde_json::json!({ "op": "frame" }),
            Box::new(move |frame| {
                let presented = frame
                    .ok()
                    .and_then(|frame| frame["lastPresentEpochMs"].as_u64());
                let Some(me) = me.upgrade() else {
                    return;
                };
                if presented.is_some_and(|at| at >= since_ms) || Instant::now() >= deadline {
                    return then();
                }
                let again = me.me.clone();
                me.overlays.after(
                    PRESENT_POLL,
                    Box::new(move || {
                        if let Some(me) = again.upgrade() {
                            me.when_presented(window, since_ms, deadline, then);
                        }
                    }),
                );
            }),
        );
    }

    pub(crate) fn hide_toast(&self, appid: &str) {
        if let Ok(window) = self.window(appid) {
            let _ = self.change(window, false, |model| {
                model.hide_toast(Some(appid), None).then_some(())
            });
        }
    }

    /// Queues `request` over `appid`'s window, its default words in `language`, the lxapp's page
    /// language. The receiver settles when it is answered, dismissed or its window goes.
    pub(crate) fn dialog(
        &self,
        appid: &str,
        language: &str,
        request: FeedbackDialog,
    ) -> Result<oneshot::Receiver<FeedbackAnswer>, String> {
        let window = self.window(appid)?;
        let words = Words::new(language);
        self.change(window, true, |model| {
            Some(model.dialog(appid, request, words))
        })?
        .ok_or_else(|| "feedback layer closed".to_string())
    }

    /// The layer over `appid`'s window for automation, while one is open.
    #[cfg(feature = "automation")]
    pub(crate) fn automation(
        &self,
        appid: &str,
    ) -> Option<Arc<dyn lingxia_automation::gpu::GpuPageAutomation>> {
        let window = self.overlays.window_of(Some(appid))?;
        let surface = (self.windows.lock().unwrap().get(&window))
            .filter(|layer| !layer.hidden)?
            .surface
            .clone()?;
        Some(Arc::new(crate::gpu_page::automation::GpuAutomation {
            native: Arc::downgrade(&surface),
        }))
    }

    /// Model state of the feedback layer over `appid`'s window (`toast`, `dialog`, `blocksInput`, `focused`).
    pub(crate) fn state(&self, appid: &str) -> serde_json::Value {
        let Some(window) = self.overlays.window_of(Some(appid)) else {
            return serde_json::json!({
                "toast": serde_json::Value::Null,
                "dialog": serde_json::Value::Null,
                "blocksInput": false,
                "focused": false,
            });
        };
        let windows = self.windows.lock().unwrap();
        match windows.get(&window).filter(|layer| !layer.hidden) {
            Some(layer) => layer.model.state(),
            None => serde_json::json!({
                "toast": serde_json::Value::Null,
                "dialog": serde_json::Value::Null,
                "blocksInput": false,
                "focused": false,
            }),
        }
    }

    /// `lx.ui.dismissDialog`: `appid`'s dialogs, shown or queued, settle as dismissed.
    pub(crate) fn dismiss(&self, appid: &str) {
        self.each_window(|model| model.cancel(Some(appid)));
    }

    /// `appid` closed: its toast goes and its dialogs settle as dismissed.
    pub(crate) fn forget(&self, appid: &str) {
        self.each_window(|model| model.forget(appid));
    }

    /// `appid` shows another page: its open dialog's glass looks at that one.
    pub(crate) fn page_shown(&self, appid: &str) {
        let surfaces: Vec<_> = (self.windows.lock().unwrap().values())
            .filter(|layer| layer.model.modal() && layer.model.front_appid() == Some(appid))
            .filter_map(|layer| layer.surface.clone())
            .collect();
        for surface in surfaces {
            surface.set_beneath(crate::gpu_page::current_token(appid));
        }
    }

    fn theme_changed(&self) {
        let layers: Vec<_> = self
            .windows
            .lock()
            .unwrap()
            .values_mut()
            .filter_map(|layer| {
                let appid = layer.accent.clone()?;
                layer.theme_revision += 1;
                Some((layer.surface.clone()?, appid, layer.theme_revision))
            })
            .collect();
        for (surface, appid, revision) in layers {
            surface.update_environment(accented((self.themes)(&appid)).push(revision));
        }
    }

    /// Every open layer takes the product's new contrast.
    pub(crate) fn contrast_changed(&self) {
        let surfaces: Vec<_> = (self.windows.lock().unwrap().values())
            .filter_map(|layer| layer.surface.clone())
            .collect();
        for surface in surfaces {
            surface.update_environment(contrast());
        }
    }

    /// The app went to the background or memory runs low: kept layers close now, showing ones
    /// once they empty. The next item pays for a new surface.
    pub(crate) fn release(&self) {
        self.release_layers(None);
    }

    pub(crate) fn release_layers(&self, background: Option<WindowId>) {
        let mut windows = self.windows.lock().unwrap();
        // A duplicate background notification finds the layer already gone.
        // Pressure (None) always cancels the pending prewarm.
        if background.is_none_or(|window| windows.contains_key(&window)) {
            *self.warm_on_return.lock().unwrap() = background.filter(|window| {
                let layer = &windows[window];
                layer.hidden && layer.model.is_empty() && !layer.release_when_idle
            });
        }
        let idle: Vec<WindowId> = (windows.iter_mut())
            .filter_map(|(window, layer)| {
                layer.release_when_idle = true;
                layer.model.is_empty().then_some(*window)
            })
            .collect();
        let released: Vec<Layer> = idle.iter().filter_map(|w| windows.remove(w)).collect();
        // Surfaces drop after the lock: dropping one closes its overlay.
        drop(windows);
        drop(released);
    }

    #[cfg(any(target_env = "ohos", test))]
    pub(crate) fn restore_hidden(&self, home: Option<&str>) {
        let pending = self.warm_on_return.lock().unwrap().take();
        if let (Some(window), Some(home)) = (pending, home)
            && self.window(home).ok() == Some(window)
        {
            self.prewarm(home, 1);
        }
    }

    /// The window closed, and its overlay with it: everything pending settles as dismissed.
    pub(crate) fn window_closed(&self, window: WindowId) {
        let layer = self.windows.lock().unwrap().remove(&window);
        let _ = self
            .warm_on_return
            .lock()
            .unwrap()
            .take_if(|id| *id == window);
        if let Some(mut layer) = layer {
            layer.model.cancel(None);
        }
    }

    fn each_window(&self, mut change: impl FnMut(&mut WindowFeedback) -> bool) {
        let windows: Vec<_> = self.windows.lock().unwrap().keys().copied().collect();
        for window in windows {
            let _ = self.change(window, false, |model| change(model).then_some(()));
        }
    }

    /// Applies `change` to `window`'s model and brings its surface up to date. `None` from
    /// `change` means nothing changed. Without `open`, a window with no layer is left alone.
    fn change<T>(
        &self,
        window: WindowId,
        open: bool,
        change: impl FnOnce(&mut WindowFeedback) -> Option<T>,
    ) -> Result<Option<T>, String> {
        let mut windows = self.windows.lock().unwrap();
        if !open && !windows.contains_key(&window) {
            return Ok(None);
        }
        let layer = windows.entry(window).or_default();
        if layer.surface.is_none() {
            // The platform calls `logic` from the View worker, never inside `open`.
            let me = self.me.clone();
            let logic = Arc::new(move |messages: Vec<ToLogic>| {
                if let Some(me) = me.upgrade() {
                    me.on_page_messages(window, messages);
                }
            });
            match self.overlays.open(window, PAGE, OverlayCover::Page, logic) {
                Ok(surface) => {
                    // The window gives the page its appearance; the product's contrast is ours.
                    surface.update_environment(contrast());
                    layer.surface = Some(Arc::from(surface));
                }
                Err(error) => {
                    windows.remove(&window);
                    return Err(error);
                }
            }
        }
        let Some(value) = change(&mut layer.model) else {
            return Ok(None);
        };
        let shown = layer.hidden && !layer.model.is_empty();
        if shown {
            layer.hidden = false;
        }
        let calls = self.sync(window, layer);
        // The item in front draws in its lxapp's accent; an empty layer keeps it for the exit.
        let accent = match layer.model.front_appid() {
            Some(appid) if layer.accent.as_deref() != Some(appid) => {
                layer.accent = Some(appid.to_string());
                layer.theme_revision += 1;
                Some((appid.to_string(), layer.theme_revision))
            }
            _ => None,
        };
        let covered = (layer.model.modal())
            .then(|| layer.model.front_appid().map(str::to_owned))
            .flatten();
        let surface = layer.surface.clone();
        // Under the lock: it carries no revision, so the last one told must be the last one raised.
        if let (Some((appid, _)), Some(surface)) = (&accent, &surface) {
            surface.set_raised_by(appid);
        }
        drop(windows);
        if let (true, Some(surface)) = (shown, &surface) {
            surface.show();
        }
        if let (Some(appid), Some(surface)) = (&covered, &surface) {
            surface.set_beneath(crate::gpu_page::current_token(appid));
        }
        // The theme file is read outside the lock, and pushed before the state that shows it.
        if let (Some((appid, revision)), Some(surface)) = (accent, &surface) {
            surface.update_environment(accented((self.themes)(&appid)).push(revision));
        }
        run(surface, calls);
        Ok(Some(value))
    }

    /// The page's data, input and focus after a change; an empty layer closes after its exit.
    fn sync(&self, window: WindowId, layer: &mut Layer) -> Vec<Call> {
        layer.revision += 1;
        layer.generation += 1;
        let modal = layer.model.modal();
        let blocks = layer.model.blocks_input();
        if layer.model.is_empty() {
            let generation = layer.generation;
            let me = self.me.clone();
            self.overlays.after(
                CLOSE_AFTER,
                Box::new(move || {
                    if let Some(me) = me.upgrade() {
                        me.close_when_drawn(window, generation, Instant::now() + PRESENT_WAIT);
                    }
                }),
            );
        }
        vec![
            Call::State(layer.revision, layer.model.data()),
            Call::Input(if blocks {
                OverlayInput::Block
            } else {
                OverlayInput::PassThrough
            }),
            Call::Focus(modal),
        ]
    }

    /// Closes the layer emptied at `generation` once its last frame shows no item. A slow
    /// renderer may still show the answered dialog: kept so, it would come back with the next
    /// item and take its first press. Undrawn by `deadline`, the layer is not kept.
    fn close_when_drawn(&self, window: WindowId, generation: u64, deadline: Instant) {
        let surface = (self.windows.lock().unwrap().get(&window))
            .filter(|layer| layer.generation == generation && !layer.hidden)
            .and_then(|layer| layer.surface.clone());
        let Some(surface) = surface else {
            return;
        };
        let me = self.me.clone();
        let asked = surface.clone();
        surface.automation(
            serde_json::json!({ "op": "frame" }),
            Box::new(move |frame| {
                let owed = frame.map_or(true, |frame| frame["owed"] == true);
                asked.automation(
                    serde_json::json!({ "op": "query", "css": ITEMS, "all": true }),
                    Box::new(move |items| {
                        let Some(me) = me.upgrade() else {
                            return;
                        };
                        let drawn = !owed && items.is_ok_and(|items| items["count"] == 0);
                        if drawn || Instant::now() >= deadline {
                            return me.close_if_idle(window, generation, drawn);
                        }
                        let again = me.me.clone();
                        me.overlays.after(
                            PRESENT_POLL,
                            Box::new(move || {
                                if let Some(me) = again.upgrade() {
                                    me.close_when_drawn(window, generation, deadline);
                                }
                            }),
                        );
                    }),
                );
            }),
        );
    }

    fn close_if_idle(&self, window: WindowId, generation: u64, keep: bool) {
        let mut windows = self.windows.lock().unwrap();
        let Some(layer) = windows.get_mut(&window) else {
            return;
        };
        if layer.generation != generation || !layer.model.is_empty() || layer.hidden {
            return;
        }
        let kept = keep
            && !layer.release_when_idle
            && layer
                .surface
                .as_ref()
                .is_some_and(|surface| surface.keep_hidden());
        if kept {
            layer.hidden = true;
            let surface = layer.surface.clone();
            // The fonts of an lxapp stay open no longer than it is asked for; the next item
            // brings its theme as it is then.
            let undress = layer.accent.take().is_some();
            layer.theme_revision += u64::from(undress);
            let revision = layer.theme_revision;
            drop(windows);
            if let Some(surface) = surface {
                surface.set_beneath(None);
                if undress {
                    surface.update_environment(accented(None).push(revision));
                }
            }
            return;
        }
        // The surface drops after the lock: dropping it closes the overlay.
        let layer = windows.remove(&window);
        drop(windows);
        drop(layer);
    }

    fn on_page_messages(&self, window: WindowId, messages: Vec<ToLogic>) {
        for message in messages {
            match message {
                // A fresh connection starts without state.
                ToLogic::Connected => {
                    let mut windows = self.windows.lock().unwrap();
                    let Some(layer) = windows.get_mut(&window) else {
                        continue;
                    };
                    layer.revision += 1;
                    let calls = vec![Call::State(layer.revision, layer.model.data())];
                    let surface = layer.surface.clone();
                    drop(windows);
                    run(surface, calls);
                }
                ToLogic::Call {
                    id, method, params, ..
                } => self.call(window, id, &method, params),
                _ => {}
            }
        }
    }

    fn call(&self, window: WindowId, id: String, method: &str, params: Option<serde_json::Value>) {
        #[derive(serde::Deserialize)]
        struct Answered {
            key: u64,
            choice: Choice,
        }
        let answered = (method == "answer")
            .then(|| serde_json::from_value::<Answered>(params?).ok())
            .flatten();
        let outcome = match &answered {
            Some(_) => Ok(serde_json::Value::Null),
            None => Err(BridgeError {
                code: "E_INVALID_ARG".into(),
                message: Some(format!("feedback page: invalid {method}")),
                reason: None,
                data: None,
            }),
        };
        let surface = self
            .windows
            .lock()
            .unwrap()
            .get(&window)
            .and_then(|layer| layer.surface.clone());
        run(surface, vec![Call::Reply(id, outcome)]);
        if let Some(Answered { key, choice }) = answered {
            let _ = self.change(window, false, |model| {
                model.answer(key, choice).then_some(())
            });
        }
    }
}

fn run(surface: Option<Arc<dyn OverlaySurface>>, calls: Vec<Call>) {
    let Some(surface) = surface else {
        return;
    };
    for call in calls {
        match call {
            Call::State(rev, state) => surface.write_state(StateWrite::Snapshot { rev, state }),
            Call::Input(input) => surface.set_input(input),
            Call::Focus(focused) => surface.set_focus(focused),
            Call::Reply(id, outcome) => surface.send(ToView::Reply { id, outcome }),
        }
    }
}

/// The default theme with `app`'s accent family, fonts and glass mode: feedback keeps the host's
/// surfaces and words but its buttons, focus and selection match the lxapp that asked, and an lxapp
/// that turned glass off gets none here either.
fn accented(app: Option<Worn>) -> Worn {
    let mut pack = lingxia_theme::default_pack();
    let Some((app, fonts)) = app.map(Worn::into_parts) else {
        return Worn::new(pack, Default::default());
    };
    pack.glass = app.glass;
    let family = |role: &str| role.contains("accent") || role == "focus" || role == "selection";
    let take = |colors: &lingxia_theme::Colors| -> lingxia_theme::Colors {
        (colors.iter())
            .filter(|(role, _)| family(role))
            .map(|(role, color)| (role.clone(), *color))
            .collect()
    };
    let (light, dark) = (take(&app.appearance.light), take(&app.appearance.dark));
    // Written accent roles without a seed are used as written; a default seed would fight them.
    if app.accent.is_some() || !light.is_empty() || !dark.is_empty() {
        pack.accent = app.accent;
    }
    pack.appearance.light.extend(light);
    pack.appearance.dark.extend(dark);
    let contrast = |colors: &Option<lingxia_theme::Colors>| {
        colors
            .as_ref()
            .map(take)
            .filter(|colors| !colors.is_empty())
    };
    pack.appearance.high_contrast_light = contrast(&app.appearance.high_contrast_light);
    pack.appearance.high_contrast_dark = contrast(&app.appearance.high_contrast_dark);
    Worn::new(pack, fonts)
}

/// The product's contrast preference as a View environment push.
fn contrast() -> serde_json::Value {
    let update = lxapp::host_contrast_update();
    serde_json::json!({
        "kind": "contrast",
        "revision": update.revision,
        "more": update.preference == lxapp::ContrastPreference::More,
    })
}
