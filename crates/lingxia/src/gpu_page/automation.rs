//! Test automation for a live GPU page: requests travel to its native shell,
//! which answers on its UI thread after the presented frame.
use super::NativePage;
use base64::Engine;
use lingxia_automation::gpu::{GpuAction, GpuFuture, GpuPageAutomation, TestEnvironment};
use serde_json::{Value, json};
use std::sync::Weak;
use tokio::sync::oneshot;

const INACTIVE: &str = "page is not active: the GPU page was disposed";
/// How often an act's result is polled (about once per frame).
const ACT_POLL: std::time::Duration = std::time::Duration::from_millis(16);
/// How long an act waits for the page to settle under a normal adapter.
const ACT_SETTLE: std::time::Duration = std::time::Duration::from_secs(4);
/// Software rasterizers (Windows WARP) need longer than the default 5 s
/// locator action budget; callers expecting a slow settle need their own timeout.
const SOFTWARE_ACT_SETTLE: std::time::Duration = std::time::Duration::from_secs(10);
const NO_FRAME: &str = "E_PAGE_NOT_READY: no presented frame";
/// How long a screenshot waits for a page's next frame: a tab revealed after its surface was
/// trimmed has nothing to read until it presents again.
const FRAME_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
/// How long a screenshot waits for a `<webview>` to draw before it fails.
const WEB_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
/// Like [`SOFTWARE_ACT_SETTLE`], a software renderer can exceed the default
/// 5 s action budget, so a slow caller needs an explicit timeout.
const SOFTWARE_WEB_WAIT: std::time::Duration = std::time::Duration::from_secs(12);
const WEB_NOT_READY: &str = "webview not drawn:";
/// Ends the page's answer to a key it does not use.
const NO_EFFECT: &str = "had no effect";

fn is_software_gpu() -> bool {
    #[cfg(target_os = "windows")]
    {
        lingxia_view_windows::lingxia_view::renderer::is_software_gpu()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

fn act_settle() -> std::time::Duration {
    if is_software_gpu() {
        SOFTWARE_ACT_SETTLE
    } else {
        ACT_SETTLE
    }
}

fn web_wait() -> std::time::Duration {
    if is_software_gpu() {
        SOFTWARE_WEB_WAIT
    } else {
        WEB_WAIT
    }
}

/// What answers automation requests: a GPU page's native shell, or a window overlay.
pub(crate) trait Automated: Send + Sync + 'static {
    fn automation(&self, request: Value, reply: super::AutomationReply);
}

impl Automated for dyn NativePage {
    fn automation(&self, request: Value, reply: super::AutomationReply) {
        NativePage::automation(self, request, reply)
    }
}

pub(crate) struct GpuAutomation<T: ?Sized + Automated> {
    pub native: Weak<T>,
}

impl<T: ?Sized + Automated> GpuAutomation<T> {
    fn request(&self, request: Value) -> GpuFuture<Value> {
        let native = self.native.upgrade();
        Box::pin(async move {
            let native = native.ok_or(INACTIVE)?;
            let (tx, rx) = oneshot::channel();
            native.automation(
                request,
                Box::new(move |reply| {
                    let _ = tx.send(reply);
                }),
            );
            drop(native);
            rx.await.map_err(|_| INACTIVE.to_owned())?
        })
    }

    fn act_in_page(&self, css: &str, index: Option<usize>, action: GpuAction) -> GpuFuture<()> {
        let action = match action {
            GpuAction::Click { force } => json!({"kind": "click", "force": force}),
            GpuAction::Fill { text, force } => {
                json!({"kind": "fill", "text": text, "force": force})
            }
            GpuAction::Type { text } => json!({"kind": "type", "text": text}),
            GpuAction::ScrollIntoView => json!({"kind": "scroll"}),
            GpuAction::HeldSpace(held) => json!({"kind": "heldSpace", "held": held}),
            GpuAction::Press { key } => json!({"kind": "press", "key": key}),
            GpuAction::SelectOption { value } => json!({"kind": "select", "value": value}),
            GpuAction::DoubleClick => json!({"kind": "dblclick"}),
            GpuAction::Blur => json!({"kind": "blur"}),
            GpuAction::Action { name } => json!({"kind": "action", "name": name}),
        };
        let reply =
            self.request(json!({"op": "act", "css": css, "index": index, "action": action}));
        let native = self.native.clone();
        let css = css.to_owned();
        Box::pin(async move {
            // The act names a call; it has happened once the worker applied it and the frame
            // settled. A drop (`E_ACT_DROPPED`) is an error the locator retries on.
            let Some(call) = reply.await?["call"].as_u64() else {
                return Ok(());
            };
            let poll = GpuAutomation { native };
            let settle = act_settle();
            let deadline = std::time::Instant::now() + settle;
            loop {
                let answer = tokio::time::timeout_at(
                    deadline.into(),
                    poll.request(json!({"op": "result", "call": call})),
                )
                .await;
                match act_progress(answer) {
                    ActProgress::Done => return Ok(()),
                    ActProgress::Disposed => {
                        // The act's handler navigated away and the dispatching page went.
                        log::info!("act on {css} counted done: its page was disposed");
                        return Ok(());
                    }
                    ActProgress::Failed(error) => return Err(error),
                    ActProgress::Pending => {}
                }
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "E_TIMEOUT: the act on {css} did not settle within {}ms",
                        settle.as_millis()
                    ));
                }
                tokio::time::sleep(ACT_POLL).await;
            }
        })
    }
}

impl<T: ?Sized + Automated> GpuPageAutomation for GpuAutomation<T> {
    fn query(
        &self,
        css: &str,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> GpuFuture<Value> {
        self.request(
            json!({"op": "query", "css": css, "index": index, "all": all, "maxText": max_text}),
        )
    }

    fn query_within(
        &self,
        css: &str,
        within: Option<&lxapp::automation::gpu::QueryScope>,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> GpuFuture<Value> {
        let within = within.map(|scope| json!({"css": scope.css, "index": scope.index}));
        self.request(json!({
            "op": "query",
            "css": css,
            "within": within,
            "index": index,
            "all": all,
            "maxText": max_text
        }))
    }

    fn hit(&self, css: Option<&str>, index: Option<usize>, point: [f64; 2]) -> GpuFuture<Value> {
        self.request(json!({"op": "hit", "css": css, "index": index, "x": point[0], "y": point[1]}))
    }

    fn input_seq(&self) -> GpuFuture<u64> {
        let reply = self.request(json!({"op": "inputSeq"}));
        Box::pin(async move {
            reply.await?["seq"]
                .as_u64()
                .ok_or_else(|| "E_NOT_SUPPORTED: inputSeq answered no seq".to_owned())
        })
    }

    fn settle(&self, after: u64) -> GpuFuture<()> {
        let reply = self.request(json!({"op": "settle", "after": after}));
        let native = self.native.clone();
        Box::pin(async move {
            let call = reply.await?["call"]
                .as_u64()
                .ok_or_else(|| "E_NOT_SUPPORTED: settle answered no call".to_owned())?;
            let poll = GpuAutomation { native };
            let settle = act_settle();
            let deadline = std::time::Instant::now() + settle;
            loop {
                let answer = tokio::time::timeout_at(
                    deadline.into(),
                    poll.request(json!({"op": "result", "call": call})),
                )
                .await;
                match act_progress(answer) {
                    ActProgress::Done | ActProgress::Disposed => return Ok(()),
                    ActProgress::Failed(error) => return Err(error),
                    ActProgress::Pending => {}
                }
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "E_TIMEOUT: the press did not settle within {}ms",
                        settle.as_millis()
                    ));
                }
                tokio::time::sleep(ACT_POLL).await;
            }
        })
    }

    fn frame_presented(&self) -> GpuFuture<()> {
        // One frame may take seconds there, and is no gap before ten.
        if is_software_gpu() {
            return Box::pin(async { Ok(()) });
        }
        let native = self.native.clone();
        Box::pin(async move {
            let page = GpuAutomation { native };
            let mut flight = Value::Null;
            loop {
                flight = page
                    .request(json!({"op": "owedFrame", "flight": flight}))
                    .await?["flight"]
                    .take();
                if flight.is_null() {
                    return Ok(());
                }
                tokio::time::sleep(ACT_POLL).await;
            }
        })
    }

    fn act(&self, css: &str, index: Option<usize>, action: GpuAction) -> GpuFuture<()> {
        let key = match &action {
            GpuAction::Press { key } if css.is_empty() => Some(key.clone()),
            _ => None,
        };
        let done = self.act_in_page(css, index, action);
        let native = self.native.clone();
        Box::pin(async move {
            let Err(error) = done.await else {
                return Ok(());
            };
            // As from a keyboard: what the page does not use goes on to its window.
            if let Some(key) = key.filter(|_| error.ends_with(NO_EFFECT))
                && let Ok(Value::Bool(true)) = (GpuAutomation { native })
                    .request(json!({"op": "windowKey", "key": key}))
                    .await
            {
                return Ok(());
            }
            Err(error)
        })
    }

    fn action(&self, name: &str, args: Option<Value>) -> GpuFuture<u64> {
        let reply = self.request(json!({"op": "action", "name": name, "args": args}));
        Box::pin(async move {
            reply.await?["call"]
                .as_u64()
                .ok_or_else(|| "E_NOT_SUPPORTED: page action answered no call".to_owned())
        })
    }

    fn result(&self, call: u64) -> GpuFuture<Option<Value>> {
        let reply = self.request(json!({"op": "result", "call": call}));
        Box::pin(async move {
            let mut reply = reply.await?;
            Ok((reply["done"] == true).then(|| reply["value"].take()))
        })
    }

    fn tree(&self) -> GpuFuture<Value> {
        self.request(json!({"op": "tree"}))
    }

    fn frame(&self) -> GpuFuture<Value> {
        self.request(json!({"op": "frame"}))
    }

    fn metrics(&self, window_ms: Option<u64>) -> GpuFuture<Value> {
        self.request(json!({"op": "frame", "windowMs": window_ms}))
    }

    fn hud(&self, on: bool) -> GpuFuture<Value> {
        self.request(json!({"op": "hud", "on": on}))
    }

    fn lose_device(&self, canvas: Option<(&str, Option<usize>)>) -> GpuFuture<Value> {
        let reply = self.request(match canvas {
            Some((css, index)) => json!({"op": "loseDevice", "css": css, "index": index}),
            None => json!({"op": "loseDevice"}),
        });
        let native = self.native.clone();
        Box::pin(async move {
            let call = reply.await?["call"]
                .as_u64()
                .ok_or_else(|| "E_NOT_SUPPORTED: loseDevice answered no call".to_owned())?;
            let poll = GpuAutomation { native };
            let deadline = std::time::Instant::now() + ACT_SETTLE;
            loop {
                let mut reply = poll.request(json!({"op": "result", "call": call})).await?;
                if reply["done"] == true {
                    return Ok(reply["value"].take());
                }
                if std::time::Instant::now() >= deadline {
                    return Err("E_TIMEOUT: loseDevice did not settle".into());
                }
                tokio::time::sleep(ACT_POLL).await;
            }
        })
    }

    fn environment(&self, pin: Option<TestEnvironment>) -> GpuFuture<Value> {
        self.request(match pin {
            Some(pin) => json!({
                "op": "environment",
                "appearance": pin.dark.map(|dark| if dark { "dark" } else { "light" }),
                "still": pin.still,
                "textScale": pin.text_scale,
                "contrast": pin
                    .high_contrast
                    .map(|high| if high { "high" } else { "standard" }),
                "now": pin.now,
                "glass": pin.glass.map(|glass| glass.name()),
            }),
            None => json!({"op": "environment", "clear": true}),
        })
    }

    fn environment_facts(&self) -> GpuFuture<Value> {
        self.request(json!({"op": "environment", "read": true}))
    }

    fn advance_motion(&self, ms: Option<f64>) -> GpuFuture<Value> {
        self.request(match ms {
            Some(ms) => json!({"op": "advanceMotion", "ms": ms}),
            None => json!({"op": "advanceMotion", "clear": true}),
        })
    }

    fn advance_frames(&self, count: u32, delta_ms: f64) -> GpuFuture<()> {
        let reply =
            self.request(json!({"op": "advanceFrames", "count": count, "deltaMs": delta_ms}));
        let native = self.native.clone();
        Box::pin(async move {
            let call = reply.await?["call"]
                .as_u64()
                .ok_or_else(|| "E_NOT_SUPPORTED: advanceFrames answered no call".to_owned())?;
            let poll = GpuAutomation { native };
            // Each step is one presented frame; allow a slow device a frame budget per step.
            let per_frame = if is_software_gpu() { 250 } else { 50 };
            let deadline = std::time::Instant::now()
                + act_settle()
                + std::time::Duration::from_millis(per_frame) * count;
            loop {
                let answer = tokio::time::timeout_at(
                    deadline.into(),
                    poll.request(json!({"op": "result", "call": call})),
                )
                .await;
                match act_progress(answer) {
                    ActProgress::Done => return Ok(()),
                    ActProgress::Disposed => return Err(INACTIVE.to_owned()),
                    ActProgress::Failed(error) => return Err(error),
                    ActProgress::Pending => {}
                }
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "E_TIMEOUT: advanceFrames({count}) did not present all its frames"
                    ));
                }
                tokio::time::sleep(ACT_POLL).await;
            }
        })
    }

    fn advance_time(&self, ms: f64) -> GpuFuture<()> {
        let reply = self.request(json!({"op": "advanceTime", "ms": ms}));
        let native = self.native.clone();
        Box::pin(async move {
            let call = reply.await?["call"]
                .as_u64()
                .ok_or_else(|| "E_NOT_SUPPORTED: advanceTime answered no call".to_owned())?;
            let poll = GpuAutomation { native };
            // Each due time that changes the page waits for its frame; at most 1000 run.
            let deadline = std::time::Instant::now()
                + ACT_SETTLE
                + std::time::Duration::from_millis(50) * 1000;
            loop {
                let answer = tokio::time::timeout_at(
                    deadline.into(),
                    poll.request(json!({"op": "result", "call": call})),
                )
                .await;
                match act_progress(answer) {
                    ActProgress::Done => return Ok(()),
                    ActProgress::Disposed => return Err(INACTIVE.to_owned()),
                    ActProgress::Failed(error) => return Err(error),
                    ActProgress::Pending => {}
                }
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "E_TIMEOUT: advanceTime({ms}) did not present its timers' frames"
                    ));
                }
                tokio::time::sleep(ACT_POLL).await;
            }
        })
    }

    fn pin_state(&self, css: &str, index: Option<usize>, hover: bool) -> GpuFuture<Value> {
        self.request(json!({"op": "pinState", "css": css, "index": index, "hover": hover}))
    }

    fn screenshot(&self, allow_not_ready: bool) -> GpuFuture<Vec<u8>> {
        let native = self.native.clone();
        Box::pin(async move {
            let ask = GpuAutomation { native };
            let start = tokio::time::Instant::now();
            let request = json!({"op": "screenshot", "allowNotReady": allow_not_ready});
            let value = loop {
                match ask.request(request.clone()).await {
                    Err(error) if error == NO_FRAME && start.elapsed() < FRAME_WAIT => {
                        tokio::time::sleep(ACT_POLL).await;
                    }
                    Err(error)
                        if error.starts_with(WEB_NOT_READY) && start.elapsed() < web_wait() =>
                    {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                    reply => break reply?,
                }
            };
            let png = value["png"].as_str().ok_or(NO_FRAME)?;
            base64::engine::general_purpose::STANDARD
                .decode(png)
                .map_err(|e| format!("GPU screenshot: {e}"))
        })
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum ActProgress {
    Done,
    Pending,
    /// The page that dispatched the act is gone.
    Disposed,
    Failed(String),
}

/// One poll of an act's result on the page instance that dispatched it.
pub(super) fn act_progress(
    answer: Result<Result<Value, String>, tokio::time::error::Elapsed>,
) -> ActProgress {
    match answer {
        Err(_) => ActProgress::Pending,
        Ok(Err(error)) if error.starts_with("page is not active") => ActProgress::Disposed,
        Ok(Err(error)) => ActProgress::Failed(error),
        Ok(Ok(reply)) if reply["done"] == true => ActProgress::Done,
        Ok(Ok(_)) => ActProgress::Pending,
    }
}
