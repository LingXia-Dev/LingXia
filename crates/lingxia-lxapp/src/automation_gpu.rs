//! GPU pages have no WebView: their automation goes through a per-page backend
//! the GPU page binding registers, answering the same query payload, so every
//! front-end (`lx.automation`, `lxdev`) reaches them through this lower half.
use super::resolve_page;
use crate::lxapp::LxApp;
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

pub type GpuFuture<T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send>>;

/// A locator action on a GPU page, addressed like the WebView path (`css` + `index`).
#[derive(Clone, Debug, PartialEq)]
pub enum GpuAction {
    Click {
        force: bool,
    },
    Fill {
        text: String,
        force: bool,
    },
    Type {
        text: String,
    },
    ScrollIntoView,
    HeldSpace(bool),
    /// A key by its DOM name; an empty selector presses on what has focus.
    Press {
        key: String,
    },
    /// Choose a `<select>` option by value, else by label.
    SelectOption {
        value: String,
    },
    /// Select the word at the match's center (text, editors); a click elsewhere.
    DoubleClick,
    /// Take keyboard focus from the match when it holds it.
    Blur,
    /// A semantic action by name, as assistive tech performs it.
    Action {
        name: String,
    },
}

/// A parent match restricting a query to its descendants.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryScope {
    pub css: String,
    pub index: usize,
}

/// What a live GPU page offers automation; implemented by the GPU page binding.
pub trait GpuPageAutomation: Send + Sync {
    /// The DOM query payload for `css`.
    fn query(
        &self,
        css: &str,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> GpuFuture<Value>;
    /// [`Self::query`], optionally restricted to descendants of `within`.
    fn query_within(
        &self,
        css: &str,
        within: Option<&QueryScope>,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> GpuFuture<Value> {
        if within.is_none() {
            return self.query(css, index, all, max_text);
        }
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding does not support scoped queries".to_owned())
        })
    }
    /// Resolve `css`/`index` and run the action through the page's input paths.
    fn act(&self, css: &str, index: Option<usize>, action: GpuAction) -> GpuFuture<()>;
    /// What a press at logical `point` of the presented frame reaches: `{node: {identity,
    /// testId?, tag} | null}`, plus `inside` (the node is the `css`/`index` match or in it) when
    /// `css` is given.
    fn hit(&self, _css: Option<&str>, _index: Option<usize>, _point: [f64; 2]) -> GpuFuture<Value> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding has no hit test".to_owned()) })
    }
    /// How many pointer inputs the page has accepted; a real press reads it before it taps.
    fn input_seq(&self) -> GpuFuture<u64> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding counts no input".to_owned()) })
    }
    /// Waits for the press past `after` to end and its effects to commit.
    /// Returns `E_TIMEOUT` when no input reached the page.
    fn settle(&self, _after: u64) -> GpuFuture<()> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding counts no input".to_owned()) })
    }
    /// Resolves once the shown page owes no frame asked for before the call; at once when it
    /// owes none.
    fn frame_presented(&self) -> GpuFuture<()> {
        Box::pin(async { Ok(()) })
    }
    /// A PNG of the presented frame. A `<webview>` whose content has not drawn yet fails it
    /// with `E_INVALID_STATE` (`webviewNotReady`), unless `allow_not_ready` takes its placeholder.
    fn screenshot(&self, allow_not_ready: bool) -> GpuFuture<Vec<u8>>;
    /// The accessibility tree of the presented frame.
    fn tree(&self) -> GpuFuture<Value> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding has no tree".to_owned()) })
    }
    /// Start page action `name` as `view.actions[name](args)` would; answers its call id.
    fn action(&self, _name: &str, _args: Option<Value>) -> GpuFuture<u64> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding has no actions".to_owned()) })
    }
    /// A started call's value once it settled and its frame is committed; `None` while pending.
    fn result(&self, _call: u64) -> GpuFuture<Option<Value>> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding has no actions".to_owned()) })
    }
    /// Presentation counters: `ui.frame` and `ui.reveal` (see `page_frame`).
    fn frame(&self) -> GpuFuture<Value> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no frame counters".to_owned())
        })
    }
    /// [`Self::frame`] with frame pacing over the last `window_ms` (default 5 s).
    fn metrics(&self, _window_ms: Option<u64>) -> GpuFuture<Value> {
        self.frame()
    }
    /// Draw the renderer's frame-statistics HUD over the page, or stop.
    fn hud(&self, _on: bool) -> GpuFuture<Value> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding has no HUD".to_owned()) })
    }
    /// Lose the page's WebGPU devices, or only the one the `(css, index)` canvas draws with,
    /// ending the canvases on them: `{ devices, canvases }`, each replacement opening when the
    /// page is next about to show.
    fn lose_device(&self, _canvas: Option<(&str, Option<usize>)>) -> GpuFuture<Value> {
        Box::pin(async { Err("E_NOT_SUPPORTED: this GPU page binding has no WebGPU".to_owned()) })
    }
    /// Pin the page's theme and still its motion for a test, or clear (`None`).
    /// Answers as [`Self::environment_facts`].
    fn environment(&self, _pin: Option<TestEnvironment>) -> GpuFuture<Value> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no test environment".to_owned())
        })
    }
    /// The pin in force with the presented frame's `textScale` and `language`.
    fn environment_facts(&self) -> GpuFuture<Value> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no test environment".to_owned())
        })
    }
    /// Hold the `index`th match of `css` hovered as a resting pointer would, or lift the pin
    /// (`hover: false`, selector ignored).
    fn pin_state(&self, _css: &str, _index: Option<usize>, _hover: bool) -> GpuFuture<Value> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no hover pin".to_owned())
        })
    }
    /// Freeze and step the animation clock by `ms` milliseconds, or restore real time (`None`).
    fn advance_motion(&self, _ms: Option<f64>) -> GpuFuture<Value> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no motion clock control".to_owned())
        })
    }
    /// On a still page, run `count` canvas frames `delta_ms` apart; resolves once the last
    /// stepped frame presented.
    fn advance_frames(&self, _count: u32, _delta_ms: f64) -> GpuFuture<()> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no canvas frame stepping".to_owned())
        })
    }
    /// On a still page, move its timers, clock and `closeAfterMs` countdowns by `ms`; resolves
    /// once the frame showing the last timer that ran presented.
    fn advance_time(&self, _ms: f64) -> GpuFuture<()> {
        Box::pin(async {
            Err("E_NOT_SUPPORTED: this GPU page binding has no timer stepping".to_owned())
        })
    }
}

/// A test run's override of a GPU page's environment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestEnvironment {
    /// `Some(true)` dark, `Some(false)` light, `None` the device's theme.
    pub dark: Option<bool>,
    /// Reduced motion on and the caret held steady.
    pub still: bool,
    /// The system text size as a factor of the default; `None` the device's.
    pub text_scale: Option<f32>,
    /// `Some(true)` increased contrast, `Some(false)` standard, `None` the device's.
    pub high_contrast: Option<bool>,
    /// The clock `useNow` and event `timeStamp`s read, epoch ms, standing still; `None` the wall clock.
    pub now: Option<u64>,
    /// What the page's and its tab bar's glass is drawn as in place of the device's choice, in a
    /// dev build. `None` the device's.
    pub glass: Option<TestGlass>,
}

/// Overrides the device either way; accessibility settings, a solid theme and CPU drawing stay solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestGlass {
    Solid,
    Glass,
}

impl TestGlass {
    pub fn parse(name: &str) -> Option<TestGlass> {
        match name {
            "solid" => Some(TestGlass::Solid),
            "glass" => Some(TestGlass::Glass),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TestGlass::Solid => "solid",
            TestGlass::Glass => "glass",
        }
    }
}

type Registry = Mutex<HashMap<String, Weak<dyn GpuPageAutomation>>>;
type OnRegister = Arc<dyn Fn(&str, Arc<dyn GpuPageAutomation>) + Send + Sync>;

fn registry() -> &'static Registry {
    static PAGES: OnceLock<Registry> = OnceLock::new();
    PAGES.get_or_init(Default::default)
}

fn on_register_hook() -> &'static OnceLock<OnRegister> {
    static HOOK: OnceLock<OnRegister> = OnceLock::new();
    &HOOK
}

/// Install a callback invoked whenever a GPU page registers with automation.
pub fn set_on_register(hook: OnRegister) {
    let _ = on_register_hook().set(hook);
}

/// What a test run makes WebGPU do in every page of the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebGpuRefusal {
    /// `requestAdapter()` resolves null.
    Adapter,
    /// `requestDevice()` rejects with OperationError.
    Device,
}

type RefuseWebGpu = Arc<dyn Fn(Option<WebGpuRefusal>) + Send + Sync>;

fn refuse_hook() -> &'static OnceLock<RefuseWebGpu> {
    static HOOK: OnceLock<RefuseWebGpu> = OnceLock::new();
    &HOOK
}

/// Install how this host refuses WebGPU; a host without GPU pages installs none.
pub fn set_refuse_webgpu(hook: RefuseWebGpu) {
    let _ = refuse_hook().set(hook);
}

/// Refuse WebGPU to every page of the process, or (`None`) stop refusing it.
pub fn refuse_webgpu(refusal: Option<WebGpuRefusal>) -> Result<(), String> {
    let hook = refuse_hook()
        .get()
        .ok_or("E_NOT_SUPPORTED: this host has no WebGPU to refuse")?;
    hook(refusal);
    Ok(())
}

/// All currently live registered GPU pages (`(instance_id, backend)`).
pub fn active_pages() -> Vec<(String, Arc<dyn GpuPageAutomation>)> {
    let mut pages = registry().lock().unwrap_or_else(|e| e.into_inner());
    pages.retain(|_, page| page.strong_count() > 0);
    pages
        .iter()
        .filter_map(|(id, weak)| weak.upgrade().map(|page| (id.clone(), page)))
        .collect()
}

/// `OWED_FRAMES_BUDGET_MS` in `@lingxia/test`.
const OWED_FRAMES_WAIT: Duration = Duration::from_secs(10);

/// Waits for the frames shown pages owe now; a page that owes none is not waited for.
pub async fn owed_frames_presented() {
    let pages = active_pages();
    let owed = pages.iter().map(|(_, page)| page.frame_presented());
    // A page that went away owes nothing.
    let _ = tokio::time::timeout(OWED_FRAMES_WAIT, futures::future::join_all(owed)).await;
}

/// Register a GPU page by its page instance id; dropping the backend unregisters it.
pub fn register(instance_id: &str, page: Weak<dyn GpuPageAutomation>) {
    let live = page.upgrade();
    {
        let mut pages = registry().lock().unwrap_or_else(|e| e.into_inner());
        pages.retain(|_, page| page.strong_count() > 0);
        pages.insert(instance_id.to_owned(), page);
    }
    if let (Some(live), Some(hook)) = (live, on_register_hook().get()) {
        hook(instance_id, live);
    }
}

/// Why the GPU page registered as `instance_id` will never be ready: its first render failed.
/// `None` for a page that drew, is still loading, or is not a GPU page.
pub(super) async fn first_frame_failure(instance_id: &str) -> Option<String> {
    let page = registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(instance_id)
        .and_then(Weak::upgrade)?;
    // Any query on a page that failed before its first frame answers with the failure.
    page.query("[data-testid=\"lx-none\"]", None, false, Some(0))
        .await
        .err()
        .filter(|error| error.starts_with("E_PAGE_FAILED:"))
}

/// The backend of a GPU page, or `None` for a WebView page (or one the
/// WebView path should report on).
pub(super) fn backend(
    app: &Arc<LxApp>,
    page: Option<&str>,
) -> Result<Option<Arc<dyn GpuPageAutomation>>, String> {
    Ok(instance_backend(app, page)?.map(|(_, page)| page))
}

/// A GPU page's automation backend and the page instance id it is registered under.
pub(super) type InstanceBackend = (String, Arc<dyn GpuPageAutomation>);

/// [`backend`] with the page instance id it is registered under.
pub(super) fn instance_backend(
    app: &Arc<LxApp>,
    page: Option<&str>,
) -> Result<Option<InstanceBackend>, String> {
    let Ok((instance, _)) = resolve_page(app, page) else {
        return Ok(None);
    };
    if instance.renderer() != crate::PageRenderer::Gpu {
        return Ok(None);
    }
    let id = instance.instance_id_string();
    let pages = registry().lock().unwrap_or_else(|e| e.into_inner());
    match pages.get(&id).and_then(Weak::upgrade) {
        Some(page) => Ok(Some((id, page))),
        None => Err("E_PAGE_NOT_READY: the GPU page has not presented".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    /// Owes a frame for so long.
    struct Owing(Duration);

    impl GpuPageAutomation for Owing {
        fn query(&self, _: &str, _: Option<usize>, _: bool, _: Option<usize>) -> GpuFuture<Value> {
            Box::pin(async { Ok(Value::Null) })
        }
        fn act(&self, _: &str, _: Option<usize>, _: GpuAction) -> GpuFuture<()> {
            Box::pin(async { Ok(()) })
        }
        fn screenshot(&self, _: bool) -> GpuFuture<Vec<u8>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn frame_presented(&self) -> GpuFuture<()> {
            let owed = self.0;
            Box::pin(async move {
                tokio::time::sleep(owed).await;
                Ok(())
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_test_waits_out_a_long_stall_but_not_one_without_end() {
        for (owed, waited) in [(3, 3), (3600, 10)] {
            let page: Arc<dyn GpuPageAutomation> = Arc::new(Owing(Duration::from_secs(owed)));
            register("test-owing", Arc::downgrade(&page));
            let began = Instant::now();
            owed_frames_presented().await;
            assert_eq!(began.elapsed().as_secs(), waited);
        }
    }
}
