//! Page failures and host `Error` log records, recorded while a host test run is active for
//! the runner to grade. Outside a run nothing is kept and recording is one atomic load.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

const CAPACITY: usize = 512;

/// Log target of the `Error` record a page's recovery panel writes; its `page_failed` event
/// already stands for it in the ring.
pub const PAGE_FAILED_LOG_TARGET: &str = "lingxia::page_failed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageEventKind {
    PageFailed,
    WebviewCrashed,
    WebviewLoadFailed,
    FrameGap,
    BlankPage,
    /// An `Error` record reached the host log.
    ErrorLog,
}

/// What a hook reports; the ring adds `seq` and the time.
#[derive(Clone, Debug)]
pub struct PageEventInput {
    pub kind: PageEventKind,
    pub app_id: Option<String>,
    pub page: Option<String>,
    pub instance: Option<String>,
    pub surface: Option<String>,
    pub code: Option<String>,
    pub message: String,
    pub gap_ms: Option<u64>,
    /// `error_log`: the log tag (`Native`, `LXLogic`, `LXView`).
    pub source: Option<String>,
    /// `error_log`: the log target.
    pub target: Option<String>,
}

impl PageEventInput {
    /// An event on page `instance`; a leading `CODE:` of `error` becomes the code.
    pub fn page(
        kind: PageEventKind,
        app_id: String,
        page: String,
        instance: String,
        error: &str,
    ) -> Self {
        let (code, message) = split_code(error);
        Self {
            kind,
            app_id: Some(app_id),
            page: Some(page),
            instance: Some(instance),
            surface: None,
            code,
            message,
            gap_ms: None,
            source: None,
            target: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageEvent {
    pub seq: u64,
    pub at_ms: u64,
    pub kind: PageEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

struct Ring {
    token: u64,
    started: Instant,
    next_seq: u64,
    events: VecDeque<PageEvent>,
}

static ARMED: AtomicBool = AtomicBool::new(false);
static TOKENS: AtomicU64 = AtomicU64::new(1);
static RING: Mutex<Option<Ring>> = Mutex::new(None);
/// Page names whose first state the run holds back; checked on every bridge ready, so the
/// empty case is one atomic load.
static HOLDING: AtomicBool = AtomicBool::new(false);
static HELD: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn ring() -> std::sync::MutexGuard<'static, Option<Ring>> {
    RING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Start recording for a run, dropping whatever an earlier run left.
pub fn arm() -> u64 {
    lingxia_log::observe_errors(record_error_log);
    let token = TOKENS.fetch_add(1, Ordering::Relaxed);
    *ring() = Some(Ring {
        token,
        started: Instant::now(),
        next_seq: 1,
        events: VecDeque::new(),
    });
    hold_first_state(Vec::new());
    ARMED.store(true, Ordering::Release);
    token
}

/// Stop recording, unless a later run armed the ring since.
pub fn disarm(token: u64) {
    let mut ring = ring();
    if ring.as_ref().is_some_and(|ring| ring.token == token) {
        *ring = None;
        ARMED.store(false, Ordering::Release);
        hold_first_state(Vec::new());
    }
}

/// Pages opened from now on, named here, never get their first state from Logic, so they show
/// the slow-load panel; an empty list ends it, as does the run's end.
pub fn hold_first_state(pages: Vec<String>) {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    HOLDING.store(!pages.is_empty(), Ordering::Release);
    *held = pages;
}

/// Whether the run holds any page's first state.
pub fn holding_first_states() -> bool {
    HOLDING.load(Ordering::Acquire)
}

/// Whether the run holds the first state of the page named `page`.
pub fn holds_first_state(page: &str) -> bool {
    holding_first_states()
        && HELD
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|held| held == page)
}

/// A run is recording.
pub fn armed() -> bool {
    ARMED.load(Ordering::Acquire)
}

pub fn record(input: PageEventInput) {
    if !armed() {
        return;
    }
    let mut guard = ring();
    let Some(ring) = guard.as_mut() else {
        return;
    };
    let seq = ring.next_seq;
    ring.next_seq += 1;
    if ring.events.len() == CAPACITY {
        ring.events.pop_front();
    }
    ring.events.push_back(PageEvent {
        seq,
        at_ms: ring.started.elapsed().as_millis() as u64,
        kind: input.kind,
        app_id: input.app_id,
        page: input.page,
        instance: input.instance,
        surface: input.surface,
        code: input.code,
        message: input.message,
        gap_ms: input.gap_ms,
        source: input.source,
        target: input.target,
    });
}

/// An `Error` log record. Browser-tab consoles are web content and `Automation` is the
/// run's own output: neither is a failure of the host or the app under test.
fn record_error_log(message: &lingxia_log::LogMessage) {
    use lingxia_log::LogTag;
    if !armed()
        || matches!(message.tag, LogTag::BrowserConsole | LogTag::Automation)
        || message.target.as_deref() == Some(PAGE_FAILED_LOG_TARGET)
    {
        return;
    }
    record(PageEventInput {
        kind: PageEventKind::ErrorLog,
        app_id: message.appid.clone(),
        page: message.path.clone(),
        instance: None,
        surface: None,
        code: None,
        message: message.message.clone(),
        gap_ms: None,
        source: Some(message.tag.as_str().to_owned()),
        target: message.target.clone(),
    });
}

/// Events after `since`, and how many after it were lost to the bound; `None` outside a run.
pub fn read(since: u64) -> Option<(Vec<PageEvent>, u64)> {
    let guard = ring();
    let ring = guard.as_ref()?;
    let first = ring.events.front().map_or(ring.next_seq, |event| event.seq);
    let dropped = first.saturating_sub(since + 1);
    let events = ring
        .events
        .iter()
        .filter(|event| event.seq > since)
        .cloned()
        .collect();
    Some((events, dropped))
}

/// Now on the clock of [`PageEvent::at_ms`]; `None` outside a run.
pub fn now_ms() -> Option<u64> {
    ring()
        .as_ref()
        .map(|ring| ring.started.elapsed().as_millis() as u64)
}

/// `VIEW_TIMEOUT: render took too long` → the code and the rest.
fn split_code(error: &str) -> (Option<String>, String) {
    if let Some((code, rest)) = error.split_once(':') {
        let is_code = code.len() >= 2
            && code.starts_with(|c: char| c.is_ascii_uppercase())
            && code
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        if is_code {
            return (Some(code.to_owned()), rest.trim_start().to_owned());
        }
    }
    (None, error.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(message: &str) -> PageEventInput {
        PageEventInput::page(
            PageEventKind::PageFailed,
            "app".into(),
            "pages/home".into(),
            "i1".into(),
            message,
        )
    }

    // One test: the ring is process-wide.
    #[test]
    fn records_only_while_armed_and_counts_what_the_bound_lost() {
        record(event("VIEW_TIMEOUT: before"));
        assert!(read(0).is_none() && now_ms().is_none());

        let token = arm();
        let before = now_ms().unwrap();
        record(event("VIEW_TIMEOUT: render took too long"));
        let (events, dropped) = read(0).unwrap();
        assert!((before..=now_ms().unwrap()).contains(&events[0].at_ms));
        assert_eq!(dropped, 0);
        assert_eq!(events[0].code.as_deref(), Some("VIEW_TIMEOUT"));
        assert_eq!(events[0].message, "render took too long");
        assert!(read(1).unwrap().0.is_empty());

        for n in 0..CAPACITY + 3 {
            record(event(&format!("plain {n}")));
        }
        let (events, dropped) = read(1).unwrap();
        assert_eq!(events.len(), CAPACITY);
        assert_eq!(dropped, 3);
        assert_eq!(events[0].code, None);

        let last = events.last().unwrap().seq;
        let log = |tag, target: Option<&str>, text: &str| {
            let mut message = lingxia_log::LogMessage::new(tag, text)
                .with_level(lingxia_log::LogLevel::Error)
                .with_appid("app");
            message.target = target.map(str::to_owned);
            record_error_log(&message);
        };
        log(
            lingxia_log::LogTag::LxAppServiceConsole,
            None,
            "Unhandled failure",
        );
        log(lingxia_log::LogTag::BrowserConsole, None, "web content");
        log(lingxia_log::LogTag::Automation, None, "the run's own");
        log(
            lingxia_log::LogTag::Native,
            Some(PAGE_FAILED_LOG_TARGET),
            "shown as page_failed",
        );
        let (events, _) = read(last).unwrap();
        assert_eq!(events.len(), 1, "only the app's own error is kept");
        assert_eq!(events[0].kind, PageEventKind::ErrorLog);
        assert_eq!(events[0].source.as_deref(), Some("LXLogic"));
        assert_eq!(events[0].app_id.as_deref(), Some("app"));

        let later = arm();
        hold_first_state(vec!["stall".to_owned()]);
        assert!(holds_first_state("stall") && !holds_first_state("home"));
        disarm(token);
        assert!(armed(), "a stale disarm leaves the newer run recording");
        assert!(holds_first_state("stall"), "and its holds");
        disarm(later);
        assert!(!armed());
        assert!(
            !holds_first_state("stall"),
            "the run's end releases its holds"
        );
        assert!(read(0).is_none());
    }
}
