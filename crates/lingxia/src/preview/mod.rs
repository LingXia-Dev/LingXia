//! The desktop media preview: `lx.media.preview` drawn as a GPU View page on the window overlay
//! surface, over the window of the lxapp that asked, in place of the platform's viewer. It answers
//! the session's callback as a platform does, so the API is the same everywhere. One preview shows
//! at a time: a newer one interrupts it.
// Installed on the desktops; the rest build it for its tests.
#![allow(dead_code)]
mod model;

#[cfg(target_os = "android")]
use lingxia_view_android::lingxia_view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
use lingxia_view_apple::lingxia_view;
#[cfg(target_env = "ohos")]
use lingxia_view_harmony::lingxia_view;
#[cfg(windows)]
use lingxia_view_windows::lingxia_view;

use crate::feedback::{OverlayCover, OverlayInput, OverlaySurface, WindowId, WindowOverlays};
use lingxia_error::Error;
use lingxia_logic::I18nKey;
use lingxia_platform::traits::media_interaction::{
    PreviewMediaRequest, PreviewPresenter, install_preview_presenter,
};
use lingxia_view::session::logic::{BridgeError, ToLogic, ToView};
use lingxia_view::session::state::StateWrite;
use model::{End, Model, Step};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

/// The built preview page (`crates/lingxia/preview`, `node crates/lingxia/preview/build.mjs`).
static PAGE: &str = include_str!("page.js");
/// An item as the page loads it: `lx-preview:<session>/<index>`. Only the live session's items
/// resolve, and only for an overlay page.
const SOURCE: &str = "lx-preview:";
/// A local picture past this is refused before it is read; the View refuses larger ones anyway.
const IMAGE_BYTES: u64 = 8 << 20;

static PREVIEWS: OnceLock<Arc<Previews>> = OnceLock::new();

/// Draw every later `lx.media.preview` over `overlays`; called once at startup.
pub(crate) fn install(overlays: Arc<dyn WindowOverlays>) {
    let previews = Previews::new(overlays);
    if PREVIEWS.set(previews.clone()).is_ok() {
        install_preview_presenter(Box::new(Installed(previews)));
    }
}

/// `window` closed, and the preview over it with it.
pub(crate) fn window_closed(window: WindowId) {
    if let Some(previews) = PREVIEWS.get() {
        previews.window_closed(window);
    }
}

/// The live preview draws in the fonts its lxapp has now.
pub(crate) fn theme_changed() {
    if let Some(previews) = PREVIEWS.get() {
        previews.theme_changed();
    }
}

/// Whether an overlay page's `src` names a preview item.
/// `appid`'s live preview, automated as a GPU page is: it is the top, focused layer of its
/// window, so keys and queries for that window's overlay reach it.
#[cfg(feature = "automation")]
pub(crate) fn automation(
    appid: &str,
) -> Option<Arc<dyn lingxia_automation::gpu::GpuPageAutomation>> {
    let live = PREVIEWS.get()?.live.lock().unwrap();
    let surface = (live.as_ref())
        .filter(|live| live.appid.as_deref() == Some(appid))?
        .surface
        .clone();
    Some(Arc::new(crate::gpu_page::automation::GpuAutomation {
        native: Arc::downgrade(&surface),
    }))
}

pub(crate) fn is_source(source: &str) -> bool {
    source.starts_with(SOURCE)
}

/// A preview item's picture: a local file, or a URL through the lxapp's HTTP store and policy.
pub(crate) async fn image_bytes(source: &str) -> Result<Vec<u8>, Error> {
    let (appid, path) = resolve(source)?;
    if is_remote(&path) {
        let app = appid
            .as_deref()
            .and_then(lxapp::try_get)
            .ok_or_else(|| Error::internal("the lxapp that opened the preview is gone"))?;
        return app.load_preview_image(&path).await;
    }
    let size = std::fs::metadata(&path)
        .map_err(|error| Error::not_found(format!("{path}: {error}")))?
        .len();
    if size > IMAGE_BYTES {
        return Err(Error::new(
            lingxia_error::code::QUOTA,
            format!(
                "{path} is past the {} MiB a picture may have",
                IMAGE_BYTES >> 20
            ),
        ));
    }
    std::fs::read(&path).map_err(|error| Error::not_found(format!("{path}: {error}")))
}

/// A preview item's video, as the player opens it.
pub(crate) fn video_url(source: &str) -> Result<String, String> {
    let (_, path) = resolve(source).map_err(|error| error.to_string())?;
    if is_remote(&path) {
        return Ok(path);
    }
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("VIDEO_NOT_FOUND: {path}"));
    }
    Ok(lxapp::LxApp::file_url(std::path::Path::new(&path)))
}

/// A URL's scheme is any case, as Logic took it.
fn is_remote(path: &str) -> bool {
    ["https://", "http://"].iter().any(|scheme| {
        path.get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
    })
}

/// The lxapp and the path (absolute, or a granted URL: Logic resolved and checked it) `source` names.
fn resolve(source: &str) -> Result<(Option<String>, String), Error> {
    let invalid = || Error::invalid_arg(format!("not a preview item: {source}"));
    let (session, index) = source
        .strip_prefix(SOURCE)
        .and_then(|rest| rest.split_once('/'))
        .ok_or_else(invalid)?;
    let (session, index) = (
        session.parse::<u64>().map_err(|_| invalid())?,
        index.parse::<usize>().map_err(|_| invalid())?,
    );
    let previews = PREVIEWS.get().ok_or_else(invalid)?;
    let live = previews.live.lock().unwrap();
    let live = (live.as_ref())
        .filter(|live| live.id == session)
        .ok_or_else(|| Error::not_found("the preview has closed"))?;
    let item = live.model.item(index).ok_or_else(invalid)?;
    Ok((live.appid.clone(), item.path.clone()))
}

struct Installed(Arc<Previews>);

impl PreviewPresenter for Installed {
    fn start(&self, request: PreviewMediaRequest) -> Result<(), Error> {
        self.0.start(request)
    }
    fn close(&self, callback_id: u64) -> Result<(), Error> {
        self.0.end(callback_id, End::Interrupted);
        Ok(())
    }
}

struct Previews {
    overlays: Arc<dyn WindowOverlays>,
    live: Mutex<Option<Live>>,
    me: Weak<Previews>,
}

struct Live {
    /// The session's callback id, which also names it to the page.
    id: u64,
    appid: Option<String>,
    window: WindowId,
    model: Model,
    surface: Arc<dyn OverlaySurface>,
    revision: u64,
    theme_revision: u64,
    labels: serde_json::Value,
}

/// The default theme in the fonts of `appid`, or of the host.
fn theme(appid: Option<&str>, revision: u64) -> serde_json::Value {
    let fonts = lxapp::theme_for(appid.unwrap_or_default())
        .map(|worn| worn.into_parts().1)
        .unwrap_or_default();
    lingxia_theme::Worn::new(lingxia_theme::default_pack(), fonts).push(revision)
}

impl Live {
    fn data(&self) -> serde_json::Value {
        let id = self.id;
        self.model
            .data(id, &self.labels, |index| format!("{SOURCE}{id}/{index}"))
    }

    /// The page's state now, to write while the lock is held.
    fn snapshot(&mut self) -> (Arc<dyn OverlaySurface>, StateWrite) {
        self.revision += 1;
        let write = StateWrite::Snapshot {
            rev: self.revision,
            state: self.data(),
        };
        (self.surface.clone(), write)
    }
}

fn labels() -> serde_json::Value {
    let t = lingxia_logic::i18n::t;
    serde_json::json!({
        "label": t(I18nKey::MediaPreviewLabel),
        "close": t(I18nKey::CommonClose),
        "previous": t(I18nKey::MediaPreviewPrevious),
        "next": t(I18nKey::MediaPreviewNext),
        "play": t(I18nKey::MediaPreviewPlay),
        "pause": t(I18nKey::MediaPreviewPause),
        "failed": t(I18nKey::MediaPreviewFailed),
    })
}

impl Previews {
    fn new(overlays: Arc<dyn WindowOverlays>) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            overlays,
            live: Mutex::default(),
            me: me.clone(),
        })
    }

    fn start(&self, request: PreviewMediaRequest) -> Result<(), Error> {
        if request.items.is_empty() {
            return Err(Error::invalid_arg("media.preview needs at least one item"));
        }
        // Refused rather than opened and closed at once.
        if !lingxia_view::HAS_GPU && !cfg!(test) && request.items.iter().all(model::is_video) {
            return Err(Error::not_supported(
                "media.preview shows no video: this app was built without the GPU renderer \
                 (`macos.gpu` or `windows.gpu` in lingxia.yaml)",
            ));
        }
        let window = (self.overlays.window_of(request.appid.as_deref()))
            .ok_or_else(|| Error::not_supported("media.preview: no window to show it over"))?;
        let id = request.callback_id;
        let theme = theme(request.appid.as_deref(), 1);
        let me = self.me.clone();
        let logic = Arc::new(move |messages: Vec<ToLogic>| {
            if let Some(me) = me.upgrade() {
                me.on_page(id, messages);
            }
        });
        // Held from the open on: the overlay is made on another thread, and a failure there ends
        // the window's preview, which must be this one by then. Overlays only post work, so
        // nothing calls back into the lock; writes leave in the order the state changed.
        let mut current = self.live.lock().unwrap();
        let surface: Arc<dyn OverlaySurface> = Arc::from(
            (self
                .overlays
                .open(window, PAGE, OverlayCover::Window, logic))
            .map_err(|error| Error::not_supported(format!("media.preview: {error}")))?,
        );
        surface.update_environment(theme);
        surface.set_input(OverlayInput::Block);
        surface.set_focus(true);
        let mut live = Live {
            id,
            appid: request.appid,
            window,
            model: Model::new(
                request.items,
                request.start_index,
                request.advance,
                request.show_index_indicator,
            ),
            surface,
            revision: 0,
            theme_revision: 1,
            labels: labels(),
        };
        let (surface, write) = live.snapshot();
        surface.write_state(write);
        let superseded = current.replace(live);
        drop(current);
        // The newer preview is up before the older one goes, so the window never shows between.
        if let Some(superseded) = superseded {
            answer(superseded, End::Interrupted);
        }
        Ok(())
    }

    /// Ends session `id` as `end`; nothing when it ended already.
    fn end(&self, id: u64, end: End) {
        let ended = {
            let mut live = self.live.lock().unwrap();
            match live.as_ref() {
                Some(current) if current.id == id => live.take(),
                _ => None,
            }
        };
        if let Some(ended) = ended {
            answer(ended, end);
        }
    }

    fn theme_changed(&self) {
        let shown = (self.live.lock().unwrap().as_mut()).map(|live| {
            live.theme_revision += 1;
            (
                live.surface.clone(),
                live.appid.clone(),
                live.theme_revision,
            )
        });
        if let Some((surface, appid, revision)) = shown {
            surface.update_environment(theme(appid.as_deref(), revision));
        }
    }

    fn window_closed(&self, window: WindowId) {
        let id = (self.live.lock().unwrap().as_ref())
            .filter(|live| live.window == window)
            .map(|live| live.id);
        if let Some(id) = id {
            self.end(id, End::Interrupted);
        }
    }

    fn on_page(&self, id: u64, messages: Vec<ToLogic>) {
        for message in messages {
            match message {
                // A fresh connection starts without state.
                ToLogic::Connected => self.show(id),
                ToLogic::Call {
                    id: call,
                    method,
                    params,
                    ..
                } => self.call(id, call, &method, params),
                _ => {}
            }
        }
    }

    /// Writes session `id`'s state to its page.
    fn show(&self, id: u64) {
        let mut live = self.live.lock().unwrap();
        // Written under the lock, so a later state never arrives before an earlier one.
        if let Some(live) = live.as_mut().filter(|live| live.id == id) {
            let (surface, write) = live.snapshot();
            surface.write_state(write);
        }
    }

    fn call(&self, id: u64, call: String, method: &str, params: Option<serde_json::Value>) {
        #[derive(serde::Deserialize)]
        struct At {
            session: u64,
            #[serde(default)]
            index: Option<usize>,
        }
        let at = params.and_then(|params| serde_json::from_value::<At>(params).ok());
        let known = matches!(method, "go" | "loaded" | "ended" | "failed" | "close");
        let surface = (self.live.lock().unwrap().as_ref())
            .filter(|live| live.id == id)
            .map(|live| live.surface.clone());
        if let Some(surface) = surface {
            let outcome = match (&at, known) {
                (Some(_), true) => Ok(serde_json::Value::Null),
                _ => Err(BridgeError {
                    code: "E_INVALID_ARG".into(),
                    message: Some(format!("media preview page: invalid {method}")),
                    reason: None,
                    data: None,
                }),
            };
            surface.send(ToView::Reply { id: call, outcome });
        }
        // A report from a page behind, or about an item no longer in view, changes nothing.
        let Some(At { session, index }) = at.filter(|at| at.session == id) else {
            return;
        };
        if method == "close" {
            return self.end(id, End::Manual);
        }
        let Some(index) = index else {
            return;
        };
        let step = {
            let mut live = self.live.lock().unwrap();
            let Some(live) = live.as_mut().filter(|live| live.id == session) else {
                return;
            };
            let model = &mut live.model;
            match method {
                "go" => model.go(index),
                _ if index != model.index() => Step::Nothing,
                "loaded" => {
                    model.loaded();
                    if let Some(ms) = model.timer_ms() {
                        self.time(id, model.epoch(), ms);
                    }
                    Step::Nothing
                }
                // An item with a duration ends by its timer, a video that plays on included.
                "ended" if model.timer_ms().is_some() => Step::Nothing,
                "ended" => model.ended(),
                "failed" => {
                    log::warn!("media preview item {index} failed");
                    model.failed()
                }
                _ => Step::Nothing,
            }
        };
        self.step(id, step);
    }

    /// Ends the item in view `ms` from now, unless it changed by then.
    fn time(&self, id: u64, epoch: u64, ms: u64) {
        let me = self.me.clone();
        self.overlays.after(
            Duration::from_millis(ms),
            Box::new(move || {
                let Some(me) = me.upgrade() else {
                    return;
                };
                let step = {
                    let mut live = me.live.lock().unwrap();
                    match live.as_mut().filter(|live| live.id == id) {
                        Some(live) if live.model.epoch() == epoch => live.model.ended(),
                        _ => return,
                    }
                };
                me.step(id, step);
            }),
        );
    }

    fn step(&self, id: u64, step: Step) {
        match step {
            Step::Nothing => {}
            Step::Show => self.show(id),
            Step::End(end) => self.end(id, end),
        }
    }
}

/// Answers the session's callback, then lets its surface go: dropping it closes the overlay.
fn answer(live: Live, end: End) {
    let payload = serde_json::json!({
        "reason": end.as_str(),
        "lastIndex": live.model.index(),
    });
    lingxia_messaging::invoke_callback(live.id, Ok(payload.to_string()));
    drop(live);
}

#[cfg(test)]
mod tests;
