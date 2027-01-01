//! The contract a platform implements to host GPU Views.
//!
//! [`crate::session::host::ViewHost`] owns the View worker, frame sequencing,
//! lifecycle tickets, input, image and bridge policy. A platform supplies only
//! the OS mechanics below and feeds OS events back as `ViewHost` calls. Unless
//! a method says otherwise the host calls it on the platform's main thread, and
//! never while holding its own locks, so an adapter may call back into the host.
use crate::DisplayList;
use crate::interaction::view::{AccessibilityEffect, Dispatch, Effect};
use crate::session::host::{Failure, FrameSnapshot, FrameTiming};
use crate::session::lifecycle::{CommitTicket, ConnectionTicket, SurfaceTicket};
use std::time::Duration;

pub(crate) mod calendar;
mod chrome;
mod environment;
pub use chrome::HostChrome;
#[cfg(test)]
pub(crate) use environment::test_environment;
pub use environment::{DeviceFacts, EnvironmentCache, obscured, touch_target};

pub type Task = Box<dyn FnOnce() + Send>;

/// Viewport and View environment sampled for one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameEnvironment {
    pub width: u16,
    pub height: u16,
    /// Device pixels per logical pixel.
    pub scale: f32,
    /// The View `env` snapshot, before the session adds its own keys.
    pub value: crate::protocol::env::Environment,
    /// A tab bar floating over the page, logical pixels: the page draws its material in this shape.
    pub tab_bar: Option<ChromeShape>,
    /// The page lies over others, as a sheet, drawer or dialog, which picks the floor it takes
    /// without a background of its own.
    pub floats: bool,
}

/// Host chrome over the page: its box `[x, y, width, height]` from the surface's top left,
/// and its corner radius.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChromeShape {
    pub rect: [f32; 4],
    pub radius: f32,
    /// Selected cell [left, top, width, height] relative to the bar, in the same units.
    pub lens: Option<[f32; 4]>,
    /// The host draws an opaque plate here, so the page draws no material under it.
    pub solid: bool,
}

/// Encodes frames on the View worker and puts them on screen on the main thread.
pub trait Presenter {
    type Frame: Send + 'static;
    /// View worker. `None` when the target cannot take a frame now. The host may drop a
    /// prepared frame without presenting it (it was superseded); dropping the value must
    /// free whatever target it holds.
    fn prepare(
        &self,
        display: DisplayList,
        surface: SurfaceTicket,
        generation: CommitTicket,
    ) -> Result<Option<Self::Frame>, String>;
    /// View worker. Whether this page's frames now go to the CPU renderer: its own GPU surface
    /// failed, whatever other pages draw on. Such a page shows its glass solid.
    fn on_cpu(&self) -> bool {
        cfg!(all(not(feature = "gpu"), not(test)))
    }
    /// View worker. This page's token while it is an overlay seen through, whose glass looks at
    /// the page beneath ([`crate::renderer::beneath`]).
    fn overlay(&self) -> Option<i64> {
        None
    }
    /// View worker. Backend metrics merged into the frame snapshot.
    fn metrics(&self, _frame: &Self::Frame) -> Option<serde_json::Value> {
        None
    }
    /// False when the target was lost; the host prepares again.
    fn present(&self, frame: Self::Frame) -> Result<bool, String>;
    /// Records a frame completed while presents are held (e.g. an occluded window) without
    /// acquiring a drawable, so readback serves it instead of an earlier presented frame.
    fn hold(&self, _frame: Self::Frame) {}
    /// Main thread, before `present`: whether presenting only queues the frame (e.g. to a
    /// raster thread). The host then holds further frames until the adapter reports
    /// [`ViewHost::deferred_presented`](crate::session::host::ViewHost::deferred_presented).
    fn deferred(&self, _frame: &Self::Frame) -> bool {
        false
    }
    /// Main thread: false while the window around a visible page is hidden and the host was not
    /// told: refused frames then wait undrawn.
    fn on_screen(&self) -> bool {
        true
    }
    /// Main thread: drop memory kept only to speed up coming frames; the page is hidden
    /// or the system is short of memory.
    fn release_transient(&self) {}
}

/// Display-synchronized callbacks.
pub trait FrameScheduler {
    /// Call [`crate::session::host::ViewHost::vsync`] on the next display frame.
    fn request_vsync(&self);
    /// Renderer work on a display frame that needs no View frame, such as showing a playing
    /// video's new frame; true asks for the next display frame too.
    fn tick(&self) -> bool {
        false
    }
}

/// Callable from any thread.
pub trait MainThread {
    fn post(&self, task: Task);
    fn post_after(&self, delay: Duration, task: Task);
    /// The next step of a motion the host drives, about `step` from now. A platform whose
    /// delays are too coarse for that runs it on the next display refresh instead.
    fn post_step(&self, step: Duration, task: Task) {
        self.post_after(step, task);
    }
}

pub trait EnvironmentSource {
    /// `None` until the surface is measured.
    fn environment(&self) -> Option<FrameEnvironment>;
    /// The user's setting for how long content that goes away by itself stays (Android's
    /// accessibility timeout, Windows's notification duration); `None` where there is none.
    /// A `closeAfterMs` countdown is never shorter.
    fn reading_time(&self) -> Option<Duration> {
        None
    }
}

/// The prefix of a source [`ImageProvider::fetch`] reads as a page `fetch` body: up to 64 MiB.
pub const FETCH_SOURCE: &str = "fetch:";
/// [`FETCH_SOURCE`] for a `HEAD`: the headers alone.
pub const FETCH_HEAD_SOURCE: &str = "fetch-head:";

/// A page `fetch`'s answer as the shell sends it: the body, then its type, the type's length
/// (u16 LE), the status (u16 LE) and this mark. Bytes without the mark are a whole `200` body.
pub const FETCH_TRAILER: &[u8; 4] = b"LXF1";

/// What goes on the system clipboard: `text` for every app, `html` for those that take formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardContent {
    pub text: String,
    pub html: Option<String>,
}

/// Told once, from any thread, whether the clipboard took what it was given. Dropped, it says no:
/// input waits behind a cut, and must not wait for good.
pub struct ClipboardDone(Option<Box<dyn FnOnce(bool) + Send>>);

impl ClipboardDone {
    pub fn new(done: impl FnOnce(bool) + Send + 'static) -> Self {
        Self(Some(Box::new(done)))
    }

    pub fn tell(mut self, done: bool) {
        if let Some(tell) = self.0.take() {
            tell(done);
        }
    }

    /// Two of it, of which the first to answer counts: for a clipboard that may never answer.
    pub fn split(mut self) -> [Self; 2] {
        let tell = std::sync::Arc::new(std::sync::Mutex::new(self.0.take()));
        [tell.clone(), tell].map(|tell| {
            Self::new(move |done| {
                let tell = tell.lock().unwrap_or_else(|p| p.into_inner()).take();
                if let Some(tell) = tell {
                    tell(done);
                }
            })
        })
    }
}

impl Drop for ClipboardDone {
    fn drop(&mut self) {
        if let Some(tell) = self.0.take() {
            tell(false);
        }
    }
}

/// What a fetch brought: the body, its status and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchAnswer {
    pub body: Vec<u8>,
    pub status: u16,
    pub content_type: Option<String>,
}

impl FetchAnswer {
    /// Reads [`FETCH_TRAILER`]'s framing back off `bytes`, without copying the body.
    pub fn from_shell(mut bytes: Vec<u8>) -> Self {
        let framed = bytes.len() >= 8 && bytes.ends_with(FETCH_TRAILER);
        if framed {
            let n = bytes.len();
            let status = u16::from_le_bytes([bytes[n - 6], bytes[n - 5]]);
            let type_len = u16::from_le_bytes([bytes[n - 8], bytes[n - 7]]) as usize;
            if let Some(type_start) = (n - 8).checked_sub(type_len) {
                let content_type = String::from_utf8_lossy(&bytes[type_start..n - 8]).into_owned();
                bytes.truncate(type_start);
                return Self {
                    body: bytes,
                    status,
                    content_type: (!content_type.is_empty()).then_some(content_type),
                };
            }
        }
        Self {
            body: bytes,
            status: 200,
            content_type: None,
        }
    }
}

/// Loads authorized image bytes without blocking; completion arrives through
/// [`crate::session::host::ViewHost::image_loaded`] with the same id.
pub trait ImageProvider {
    fn fetch(&self, id: u64, source: &str);
    /// The request became obsolete; drop its transport.
    fn cancel(&self, id: u64);
    /// Resolves `<video src>` under the page's authority; `None` plays sources as given.
    fn video_resolver(&self) -> Option<crate::scene::video::VideoResolver> {
        None
    }
    /// Writes `canvas.toImage`'s encoded bytes as a temporary file of the page's app, answering
    /// its path; `None`: pictures are refused.
    fn picture_writer(&self) -> Option<PictureWriter> {
        None
    }
}

/// Publishes accessibility events; the OS pulls nodes through
/// [`crate::session::host::ViewHost::semantics`].
pub trait AccessibilitySink {
    fn announce(&self, events: &[AccessibilityEffect]);
    /// An activation ran a click handler.
    fn clicked(&self);
}

/// The OS text input connection; editor policy itself stays in the session.
pub trait InputMethod {
    /// Reconcile the input connection with a presented frame's focused editor.
    fn reconcile(&self, frame: &FrameSnapshot);
    /// Focus or place the caret in an editor ([`Dispatch::Editor`]).
    fn focus(&self, editor: &Dispatch, frame: &FrameSnapshot);
    /// The page's last autofillable field left ([`crate::interaction::ime::autofillable`]): the
    /// system may offer to save what was entered. Runs before that frame's [`Self::reconcile`].
    fn autofill_ended(&self) {}
    /// A non-editor activation is about to run; end text input.
    fn activation(&self);
    /// Input typed behind a key the page took waits here as it came, not as edits: the key may
    /// give another editor the focus.
    fn hold_input(&self, _hold: Hold) {}
    /// An editor's `keys` heard `key`, let it pass, and the View has no use for it: the platform
    /// does what it does with the key unlisted, ahead of the input that waits.
    fn editor_key_left(&self, _key: crate::interaction::view::Key) {}
    /// The page instance ended; drop the connection without blurring.
    fn reset(&self);
    /// Apply an accessibility or automation edit to `node`'s editor: replace its
    /// text, or with `text` absent select `start..end` (-1, -1: the end).
    fn edit_text(&self, node: usize, text: Option<&str>, start: i32, end: i32) -> EditOutcome;
}

/// What happens to input typed behind a key ([`InputMethod::hold_input`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Keep it, in order, from now on.
    Begin,
    /// Act on it as if typed now, once an editor still connecting is there: text goes to the
    /// focused editor or nowhere, a fresh press to what has the focus. A repeat without an editor
    /// is dropped: a held key never presses what its handler focused.
    End,
    /// The page is gone or off screen: forget it.
    Drop,
}

/// What became of an [`InputMethod::edit_text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    /// Accepted; it shows in a coming frame.
    Applied,
    /// The editor is still connecting; the core sends it again shortly.
    NotReady,
    /// It can never apply (not editable, invalid text or range).
    Failed,
}

/// Pressed/focus feedback, haptics, gesture claims and fling physics.
pub trait Feedback {
    fn apply(&self, effects: &[Effect]);
}

/// Page-level outcomes the embedding host reacts to.
pub trait HostEvents {
    /// The shell that owns this page, fixed by the adapter at creation.
    fn sensor_owner(&self) -> Option<i64> {
        None
    }
    fn loaded(&self);
    fn presented(&self, frame: &FrameSnapshot, timing: &FrameTiming);
    /// The View worker thread: what the View sends Logic for `connection`, in order. It goes
    /// straight to Logic's queue; waiting on the main thread would add a hop per event.
    fn logic(&self, connection: ConnectionTicket, messages: Vec<crate::session::logic::ToLogic>);
    /// What became of Logic's typed state writes for `connection`.
    fn state(&self, connection: ConnectionTicket, signal: crate::session::state::StateSignal);
    /// Restart the Logic connection after a session failure; false when it cannot.
    fn restart(&self, connection: ConnectionTicket) -> bool;
    /// Show host recovery chrome, or clear it with `None`.
    fn recovery(&self, failure: Option<&Failure>);
    /// Put this page on screen in place of the outgoing one, from [`ViewHost::reveal`].
    /// `hold_surface`: no current frame yet, so keep the target hidden until a
    /// later `revealed(false)`.
    ///
    /// [`ViewHost::reveal`]: crate::session::host::ViewHost::reveal
    fn revealed(&self, hold_surface: bool) {
        let _ = hold_surface;
    }
    /// After [`ViewHost::cover`], a frame reached the screen at the current size: drop the
    /// host's snapshot.
    ///
    /// [`ViewHost::cover`]: crate::session::host::ViewHost::cover
    fn uncover(&self) {}
    /// Show `cursor` for the mouse or pen over the page; sent on change only. `None`: the pointer
    /// left the page or rests on an embedded surface (`<webview>`), whose own cursor stands.
    fn cursor(&self, cursor: Option<crate::interaction::cursor::Cursor>) {
        let _ = cursor;
    }
    /// Put `content` on the system clipboard and say with `done` whether it is there.
    fn write_clipboard(&self, content: &ClipboardContent, done: ClipboardDone) {
        let _ = (content, done);
    }
    /// Whether the clipboard holds something to paste, answered without reading it: a read may
    /// ask the person first.
    fn can_paste(&self) -> bool {
        true
    }
    /// Show, move or hide (`None`) the floating text menu.
    fn text_menu(&self, menu: Option<&crate::session::host::TextMenu>) {
        let _ = menu;
    }
    fn warn(&self, message: &str);
    /// Main thread: a page shown and already drawn presented a frame `owed` after it was asked
    /// for, past [`crate::session::host::FRAME_GAP`].
    fn frame_gap(&self, _owed: Duration) {}
    /// Main thread: the page was on screen `blank` with nothing of its own drawn (revealed
    /// before its first frame), past [`crate::session::host::BLANK_TOLERANCE`].
    fn blank_shown(&self, _blank: Duration) {}
    /// Whether a page revealed before its first frame (`revealed(true)`) leaves the outgoing
    /// page on screen until it draws: then the wait is overdue, not blank.
    fn holds_outgoing(&self) -> bool {
        false
    }
    /// The View worker thread: a line the page's `console` wrote.
    fn console(&self, level: log::Level, message: &str) {
        log::log!(target: "lingxia_view::console", level, "{message}");
    }
    /// Diagnostic detail (one line per executed click, say); adapters log it at debug level.
    fn debug(&self, _message: &str) {}
    /// Main thread: the host chrome this page's palette asks for, on change and before the
    /// frame that first uses it.
    fn host_chrome(&self, _chrome: &HostChrome) {}
    /// Main thread: reconcile mounted `<webview>` instances with the presented frame.
    fn sync_webviews(&self, _mounts: &[crate::scene::webview::WebViewMount]) {}
    /// Main thread: picture each of `web_ids` at `scale` device pixels per point and hand the
    /// PNGs to [`crate::session::host::ViewHost::webview_picture`]. Without it a web view that
    /// cannot show live draws its box's background instead.
    fn picture_webviews(&self, _web_ids: &[String], _scale: f32) {}
    /// Main thread: exit web-initiated fullscreen on `web_id`.
    fn exit_webview_fullscreen(&self, _web_id: &str) {}
    /// Main thread: what the page asks of the document in `web_id`.
    fn command_webview(&self, _web_id: &str, _command: crate::scene::webview::WebViewCommand) {}
    /// Main thread: tear down all `<webview>` mounts on page reload, park or dispose.
    fn clear_webviews(&self) {}
    /// Main thread: whether the page has a way to show a `<video>`. Without one its videos fail,
    /// so the page can say so.
    fn shows_video(&self) -> bool {
        true
    }
}

/// Monotonic time for animation and presentation scheduling. Any thread.
pub trait Clock {
    fn now(&self) -> Duration;
}

/// Writes a canvas picture's encoded bytes (`png` or `jpg`) as a temporary file; answers its path.
pub type PictureWriter =
    std::sync::Arc<dyn Fn(&[u8], &str) -> Result<String, String> + Send + Sync>;

/// Everything a platform implements.
pub trait PlatformAdapter:
    Presenter
    + FrameScheduler
    + MainThread
    + EnvironmentSource
    + ImageProvider
    + AccessibilitySink
    + InputMethod
    + Feedback
    + HostEvents
    + Clock
    + Send
    + Sync
    + 'static
{
}
impl<
    T: Presenter
        + FrameScheduler
        + MainThread
        + EnvironmentSource
        + ImageProvider
        + AccessibilitySink
        + InputMethod
        + Feedback
        + HostEvents
        + Clock
        + Send
        + Sync
        + 'static,
> PlatformAdapter for T
{
}

#[cfg(test)]
mod tests {
    #[test]
    fn of_two_that_answer_for_the_clipboard_the_first_counts() {
        let (told, answers) = std::sync::mpsc::channel();
        let done = super::ClipboardDone::new(move |done| told.send(done).unwrap());
        let [written, late] = done.split();
        late.tell(false);
        written.tell(true);
        assert_eq!(answers.iter().collect::<Vec<_>>(), [false]);
    }
}
