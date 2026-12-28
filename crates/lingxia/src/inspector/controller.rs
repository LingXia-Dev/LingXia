//! Logic controller for the built-in Runner Inspector GPU page.
//!
//! Bridges `lingxia_view::session::logic::{ToLogic, ToView}` RPCs and
//! pushes throttled `StateWrite::Snapshot` updates whenever the telemetry hub
//! changes, toast timers expire, or the user interacts with filters/tabs/selection.

use super::hub::{
    InspectorHub, LogFilter, NetFilter, NetworkEntry, UiPrefs, build_curl, curl_lacks_body,
    replay_blocked,
};
use super::mocks::MockPanel;
use super::{ClipboardWriter, InspectorSurface, lingxia_view};
use bytes::Bytes;
use http::Request as HttpRequest;
use http_body_util::{BodyExt, Full};
use lingxia_control_protocol::methods::session::mock as mock_method;
use lingxia_view::session::logic::{BridgeError, ToLogic, ToView};
use lingxia_view::session::state::StateWrite;
use rong_rt::http::{HttpBody, NetworkRequestKind, NetworkRequestTag, RequestOptions};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PUSH_THROTTLE: Duration = Duration::from_millis(60);
const TOAST_TTL: Duration = Duration::from_millis(2600);
const REPLAY_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REPLAY_DRAIN_BYTES: usize = 16 * 1024 * 1024;

struct UiState {
    tab: String,
    net_filter: NetFilter,
    log_filter: LogFilter,
    selected_request_id: Option<String>,
    detail_tab: String,
    payload_mode: String,
    response_mode: String,
    split_ratio: f64,
    preserve_log: bool,
    auto_scroll: bool,
    mock_restart: bool,
    toast: Option<(String, u64, Instant)>,
    toast_seq: u64,
    rev: u64,
}

impl UiState {
    fn from_hub(hub: &InspectorHub) -> Self {
        let prefs = hub.load_ui_prefs();
        Self {
            tab: prefs.tab,
            net_filter: prefs.net_filter,
            log_filter: prefs.log_filter,
            selected_request_id: None,
            detail_tab: prefs.detail_tab,
            payload_mode: prefs.payload_mode,
            response_mode: prefs.response_mode,
            split_ratio: prefs.split_ratio,
            preserve_log: hub.preserve_log(),
            auto_scroll: prefs.auto_scroll,
            mock_restart: prefs.mock_restart,
            toast: None,
            toast_seq: 0,
            rev: 0,
        }
    }

    fn to_prefs(&self) -> UiPrefs {
        UiPrefs {
            tab: self.tab.clone(),
            net_filter: self.net_filter.clone(),
            log_filter: self.log_filter.clone(),
            detail_tab: self.detail_tab.clone(),
            payload_mode: self.payload_mode.clone(),
            response_mode: self.response_mode.clone(),
            split_ratio: self.split_ratio,
            auto_scroll: self.auto_scroll,
            mock_restart: self.mock_restart,
        }
    }
}

pub struct InspectorSession {
    hub: Arc<InspectorHub>,
    ui: Arc<Mutex<UiState>>,
    surface: Arc<dyn InspectorSurface>,
    clipboard: Option<ClipboardWriter>,
    alive: Arc<AtomicBool>,
    /// Held from building a snapshot to handing it over, so an older one never lands last.
    pushing: Mutex<()>,
    dirty_tx: Sender<()>,
    mocks: Arc<MockPanel>,
    _listener: Arc<dyn Fn() + Send + Sync>,
}

impl InspectorSession {
    pub fn attach(
        hub: Arc<InspectorHub>,
        clipboard: Option<ClipboardWriter>,
        surface: Arc<dyn InspectorSurface>,
    ) -> Arc<Self> {
        let (dirty_tx, dirty_rx) = mpsc::channel::<()>();
        let alive = Arc::new(AtomicBool::new(true));
        let ui = UiState::from_hub(&hub);
        let mocks = MockPanel::start(dirty_tx.clone());
        mocks.show(ui.tab == "mock");
        let ui = Arc::new(Mutex::new(ui));

        let notify_tx = dirty_tx.clone();
        let listener: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = notify_tx.send(());
        });
        hub.subscribe(&listener);

        let session = Arc::new(Self {
            hub,
            ui,
            surface,
            clipboard,
            alive,
            pushing: Mutex::new(()),
            dirty_tx,
            mocks,
            _listener: listener,
        });

        let session_bg = Arc::clone(&session);
        let _ = std::thread::Builder::new()
            .name("lx-inspector-push".into())
            .spawn(move || push_loop(session_bg, dirty_rx));

        session
    }

    pub fn close(&self) {
        self.alive.store(false, Ordering::Relaxed);
        self.mocks.close();
        let _ = self.dirty_tx.send(());
    }

    pub fn handle_messages(&self, messages: Vec<ToLogic>) {
        for msg in messages {
            match msg {
                ToLogic::Connected => {
                    self.push_snapshot();
                }
                ToLogic::Call {
                    id, method, params, ..
                } => {
                    let outcome = self.handle_call(&method, params.unwrap_or(Value::Null));
                    self.surface.send(ToView::Reply { id, outcome });
                    self.push_snapshot();
                    let _ = self.dirty_tx.send(());
                }
                _ => {}
            }
        }
    }

    fn persist_prefs(&self, ui: &UiState) {
        self.hub.save_ui_prefs(ui.to_prefs());
    }

    fn handle_call(&self, method: &str, params: Value) -> Result<Value, BridgeError> {
        match method {
            "setTab" => {
                if let Some(tab) = params.get("tab").and_then(Value::as_str)
                    && matches!(tab, "network" | "console" | "mock")
                {
                    let mut ui = self.lock_ui();
                    ui.tab = tab.to_string();
                    self.persist_prefs(&ui);
                    self.mocks.show(tab == "mock");
                }
                Ok(json!({ "ok": true }))
            }
            "setNetFilter" => {
                let mut ui = self.lock_ui();
                if params.get("reset").and_then(Value::as_bool) == Some(true) {
                    let sort_by = ui.net_filter.sort_by.clone();
                    let sort_dir = ui.net_filter.sort_dir.clone();
                    ui.net_filter = NetFilter {
                        sort_by,
                        sort_dir,
                        ..NetFilter::default()
                    };
                }
                if let Some(source) = params.get("source").and_then(Value::as_str) {
                    ui.net_filter.source = source.to_string();
                }
                if let Some(status) = params.get("status").and_then(Value::as_str) {
                    ui.net_filter.status = status.to_string();
                }
                if let Some(query) = params.get("query").and_then(Value::as_str) {
                    ui.net_filter.query = query.to_string();
                }
                if let Some(search_bodies) = params.get("searchBodies").and_then(Value::as_bool) {
                    ui.net_filter.search_bodies = search_bodies;
                }
                if let Some(sort_by) = params.get("sortBy").and_then(Value::as_str) {
                    ui.net_filter.sort_by = sort_by.to_string();
                }
                if let Some(sort_dir) = params.get("sortDir").and_then(Value::as_str)
                    && matches!(sort_dir, "asc" | "desc")
                {
                    ui.net_filter.sort_dir = sort_dir.to_string();
                }
                if let Some(col) = params.get("toggleSort").and_then(Value::as_str) {
                    cycle_net_sort(&mut ui.net_filter, col);
                }
                self.persist_prefs(&ui);
                Ok(json!({ "ok": true }))
            }
            "setLogFilter" => {
                let mut ui = self.lock_ui();
                if params.get("reset").and_then(Value::as_bool) == Some(true) {
                    let collapse_dups = ui.log_filter.collapse_dups;
                    ui.log_filter = LogFilter {
                        collapse_dups,
                        ..LogFilter::default()
                    };
                }
                if let Some(source) = params.get("source").and_then(Value::as_str) {
                    ui.log_filter.source = source.to_string();
                }
                if let Some(app) = params.get("app").and_then(Value::as_str) {
                    ui.log_filter.app = app.to_string();
                }
                if let Some(query) = params.get("query").and_then(Value::as_str) {
                    ui.log_filter.query = query.to_string();
                }
                if let Some(regex) = params.get("regex").and_then(Value::as_bool) {
                    ui.log_filter.regex = regex;
                }
                if let Some(collapse) = params.get("collapseDups").and_then(Value::as_bool) {
                    ui.log_filter.collapse_dups = collapse;
                }
                if let Some(levels) = params.get("levels").and_then(Value::as_array) {
                    let parsed: Vec<String> = levels
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                    ui.log_filter.levels = if parsed.is_empty() {
                        LogFilter::default().levels
                    } else {
                        parsed
                    };
                }
                if let Some(toggle_level) = params.get("toggleLevel").and_then(Value::as_str) {
                    ui.log_filter.toggle_level(toggle_level);
                }
                self.persist_prefs(&ui);
                Ok(json!({ "ok": true }))
            }
            "selectRequest" => {
                let mut ui = self.lock_ui();
                ui.selected_request_id = params
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                self.hub
                    .keep_open_request(ui.selected_request_id.as_deref());
                Ok(json!({ "ok": true }))
            }
            "setDetailTab" => {
                if let Some(tab) = params.get("tab").and_then(Value::as_str) {
                    let mut ui = self.lock_ui();
                    ui.detail_tab = tab.to_string();
                    self.persist_prefs(&ui);
                }
                Ok(json!({ "ok": true }))
            }
            "setPayloadMode" => {
                if let Some(mode) = params.get("mode").and_then(Value::as_str)
                    && matches!(mode, "pretty" | "raw")
                {
                    let mut ui = self.lock_ui();
                    ui.payload_mode = mode.to_string();
                    self.persist_prefs(&ui);
                }
                Ok(json!({ "ok": true }))
            }
            "setResponseMode" => {
                if let Some(mode) = params.get("mode").and_then(Value::as_str)
                    && matches!(mode, "pretty" | "raw")
                {
                    let mut ui = self.lock_ui();
                    ui.response_mode = mode.to_string();
                    self.persist_prefs(&ui);
                }
                Ok(json!({ "ok": true }))
            }
            "setSplitRatio" => {
                if let Some(ratio) = params.get("ratio").and_then(Value::as_f64) {
                    let mut ui = self.lock_ui();
                    ui.split_ratio = ratio.clamp(0.25, 0.78);
                    self.persist_prefs(&ui);
                }
                Ok(json!({ "ok": true }))
            }
            "setPreserveLog" => {
                if let Some(v) = params.get("preserve").and_then(Value::as_bool) {
                    self.hub.set_preserve_log(v);
                    let mut ui = self.lock_ui();
                    ui.preserve_log = v;
                }
                Ok(json!({ "ok": true }))
            }
            "toggleAutoScroll" => {
                let mut ui = self.lock_ui();
                if let Some(v) = params.get("enabled").and_then(Value::as_bool) {
                    ui.auto_scroll = v;
                } else {
                    ui.auto_scroll = !ui.auto_scroll;
                }
                self.persist_prefs(&ui);
                Ok(json!({ "ok": true }))
            }
            "clearNetwork" => {
                self.hub.clear_network();
                let mut ui = self.lock_ui();
                ui.selected_request_id = None;
                set_toast(&mut ui, "Network cleared");
                Ok(json!({ "ok": true }))
            }
            "clearLogs" => {
                self.hub.clear_logs();
                let mut ui = self.lock_ui();
                set_toast(&mut ui, "Console cleared");
                Ok(json!({ "ok": true }))
            }
            "clearActive" => {
                let active_tab = self.lock_ui().tab.clone();
                if active_tab == "mock" && self.mocks.available() {
                    // Nothing there is a log.
                } else if active_tab == "console" {
                    self.hub.clear_logs();
                    let mut ui = self.lock_ui();
                    set_toast(&mut ui, "Console cleared");
                } else {
                    self.hub.clear_network();
                    let mut ui = self.lock_ui();
                    ui.selected_request_id = None;
                    set_toast(&mut ui, "Network cleared");
                }
                Ok(json!({ "ok": true }))
            }
            "copyText" => {
                let text = params
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let label = params
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Copied");
                self.copy_to_clipboard(text, label);
                Ok(json!({ "ok": true }))
            }
            "copyUrl" => {
                let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
                if let Some(entry) = self.hub.get_request(id) {
                    self.copy_to_clipboard(&entry.url, "Copied URL");
                }
                Ok(json!({ "ok": true }))
            }
            "copyCurl" => {
                let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
                if let Some(entry) = self.hub.get_request(id) {
                    let curl = build_curl(&entry);
                    let label = if curl_lacks_body(&entry) {
                        "Copied as cURL without the request body (binary or not captured whole)"
                    } else {
                        "Copied as cURL"
                    };
                    self.copy_to_clipboard(&curl, label);
                }
                Ok(json!({ "ok": true }))
            }
            "copyPayload" => {
                let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
                let raw = self.lock_ui().payload_mode == "raw";
                if let Some(entry) = self.hub.get_request(id)
                    && let Some(body) = &entry.request_body
                {
                    if body.shown().is_none() {
                        let mut ui = self.lock_ui();
                        set_toast(
                            &mut ui,
                            "Binary or omitted payload cannot be copied as text",
                        );
                    } else {
                        let text = if raw { body.raw() } else { body.pretty() };
                        self.copy_to_clipboard(&text, "Copied request payload");
                    }
                }
                Ok(json!({ "ok": true }))
            }
            "copyResponse" => {
                let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
                let raw = self.lock_ui().response_mode == "raw";
                if let Some(entry) = self.hub.get_request(id) {
                    if let Some(body) = &entry.response_body {
                        if body.shown().is_none() {
                            let mut ui = self.lock_ui();
                            set_toast(&mut ui, "Binary response cannot be copied as text");
                        } else {
                            let text = if raw { body.raw() } else { body.pretty() };
                            self.copy_to_clipboard(&text, "Copied response body");
                        }
                    } else if !entry.events.is_empty() {
                        let text = serde_json::to_string_pretty(&entry.events).unwrap_or_default();
                        self.copy_to_clipboard(&text, "Copied stream events");
                    }
                }
                Ok(json!({ "ok": true }))
            }
            "replayRequest" => {
                let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
                let Some(entry) = self.hub.get_request(id) else {
                    let mut ui = self.lock_ui();
                    set_toast(&mut ui, "Request is no longer in buffer");
                    return Ok(json!({ "ok": false }));
                };
                match spawn_request_replay(&entry) {
                    Ok(note) => {
                        let mut ui = self.lock_ui();
                        set_toast(&mut ui, &note);
                        Ok(json!({ "ok": true }))
                    }
                    Err(err) => {
                        let mut ui = self.lock_ui();
                        set_toast(&mut ui, &err);
                        Ok(json!({ "ok": false, "error": err }))
                    }
                }
            }
            "setMockRestart" => {
                if let Some(v) = params.get("restart").and_then(Value::as_bool) {
                    let mut ui = self.lock_ui();
                    ui.mock_restart = v;
                    self.persist_prefs(&ui);
                }
                Ok(json!({ "ok": true }))
            }
            "selectMock" => {
                let mode = params.get("mode").and_then(Value::as_str);
                let Some(mode @ ("all" | "none")) = mode else {
                    return Err(invalid_arg("selectMock needs a mode"));
                };
                let target = params.get("target").and_then(Value::as_str);
                let to = if mode == "all" { "mock" } else { "real" };
                Ok(self.change_mocks(
                    mock_method::SELECT,
                    json!({ "mode": mode, "targets": target.map(|target| vec![target]) }),
                    match target {
                        Some(target) => format!("{target} → {to}"),
                        None => format!("Everything → {to}"),
                    },
                ))
            }
            "useScenario" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Err(invalid_arg("useScenario needs a name"));
                };
                Ok(self.change_mocks(
                    mock_method::USE,
                    json!({ "name": name, "installedMs":params["installedMs"], "resetState":params["resetState"] }),
                    format!("Scenario {name}"),
                ))
            }
            "reloadMockApp" => {
                Ok(self.change_mocks(mock_method::RELOAD, json!({}), "Reload app".into()))
            }
            "openScenarioEntry" => Ok(self.change_mocks(
                mock_method::OPEN_ENTRY,
                json!({"installedMs":params["installedMs"], "page":params["page"]}),
                "Open page".into(),
            )),
            "clearScenario" => Ok(self.change_mocks(
                mock_method::CLEAR,
                json!({"installedMs":params["installedMs"]}),
                "No scenario".into(),
            )),
            "resetMocks" => Ok(self.change_mocks(
                mock_method::RESET,
                json!({}),
                "Back to the startup selection".into(),
            )),
            "dismissMockError" => {
                self.mocks.dismiss_error();
                Ok(json!({ "ok": true }))
            }
            other => Err(BridgeError {
                code: "E_INVALID_ARG".into(),
                message: Some(format!("unknown inspector method: {other}")),
                reason: None,
                data: None,
            }),
        }
    }

    /// Start one change on the Mock tab; its outcome shows there.
    fn change_mocks(&self, method: &'static str, mut params: Value, doing: String) -> Value {
        if !matches!(method, mock_method::RELOAD | mock_method::OPEN_ENTRY) {
            params["restart"] = json!(self.lock_ui().mock_restart);
        }
        let ui = Arc::clone(&self.ui);
        let started = self.mocks.change(method, params, doing, move |applied| {
            let mut ui = ui.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            set_toast(&mut ui, &applied);
        });
        json!({ "ok": started })
    }

    fn copy_to_clipboard(&self, text: &str, toast_label: &str) {
        if let Some(writer) = &self.clipboard {
            writer(text);
        }
        let mut ui = self.lock_ui();
        set_toast(&mut ui, toast_label);
    }

    fn lock_ui(&self) -> std::sync::MutexGuard<'_, UiState> {
        self.ui
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn next_toast_timeout(&self) -> Option<Duration> {
        let mut ui = self.lock_ui();
        let (_, _, expires_at) = ui.toast.as_ref()?;
        let now = Instant::now();
        if now >= *expires_at {
            ui.toast = None;
            Some(Duration::ZERO)
        } else {
            Some(*expires_at - now)
        }
    }

    fn push_snapshot(&self) {
        let _pushing = self
            .pushing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (rev, snapshot) = {
            let mut ui = self.lock_ui();
            ui.rev += 1;
            ui.preserve_log = self.hub.preserve_log();
            if ui
                .toast
                .as_ref()
                .is_some_and(|(_, _, expires_at)| Instant::now() >= *expires_at)
            {
                ui.toast = None;
            }
            if let Some(sel_id) = ui.selected_request_id.as_deref()
                && self.hub.get_request(sel_id).is_none()
            {
                ui.selected_request_id = None;
            }
            let mut data = self.hub.build_view_data(
                &ui.net_filter,
                &ui.log_filter,
                ui.selected_request_id.as_deref(),
            );
            let visible_selected_id = data["network"]["selected"]
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string);
            let toast = ui
                .toast
                .as_ref()
                .map(|(text, seq, _)| json!({ "text": text, "seq": seq }));
            let mut state = json!({
                "tab": ui.tab,
                "preserveLog": ui.preserve_log,
                "autoScroll": ui.auto_scroll,
                "detailTab": ui.detail_tab,
                "payloadMode": ui.payload_mode,
                "responseMode": ui.response_mode,
                "splitRatio": ui.split_ratio,
                "selectedRequestId": visible_selected_id,
                "netFilter": {
                    "source": ui.net_filter.source,
                    "status": ui.net_filter.status,
                    "query": ui.net_filter.query,
                    "searchBodies": ui.net_filter.search_bodies,
                    "sortBy": ui.net_filter.sort_by,
                    "sortDir": ui.net_filter.sort_dir,
                },
                "logFilter": {
                    "source": ui.log_filter.source,
                    "app": ui.log_filter.app,
                    "levels": ui.log_filter.levels,
                    "query": ui.log_filter.query,
                    "regex": ui.log_filter.regex,
                    "collapseDups": ui.log_filter.collapse_dups,
                },
                "toast": toast,
            });
            state["mock"] = self.mocks.view(ui.mock_restart);
            let active = &state["mock"]["session"]["scenario"];
            if ui.tab == "mock"
                && let (Some(appid), Some(since)) =
                    (active["appid"].as_str(), active["installedMs"].as_u64())
                && self.hub.other_stream_open(appid, since)
            {
                state["mock"]["session"]["scenario"]["otherStream"] = json!(true);
            }
            // Moved, not cloned: these hold every row.
            state["network"] = data["network"].take();
            state["console"] = data["console"].take();
            (ui.rev, state)
        };
        self.surface.write_state(StateWrite::Snapshot {
            rev,
            state: snapshot,
        });
    }
}

fn invalid_arg(message: &str) -> BridgeError {
    BridgeError {
        code: "E_INVALID_ARG".into(),
        message: Some(message.into()),
        reason: None,
        data: None,
    }
}

fn cycle_net_sort(filter: &mut NetFilter, col: &str) {
    if !matches!(
        col,
        "status" | "method" | "source" | "name" | "size" | "duration"
    ) {
        filter.sort_by = "seq".into();
        filter.sort_dir = "asc".into();
        return;
    }
    // Numeric/severity columns default to `desc` on first click (slowest, largest, 5xx first).
    let primary_dir = if matches!(col, "duration" | "size" | "status") {
        "desc"
    } else {
        "asc"
    };
    let secondary_dir = if primary_dir == "desc" { "asc" } else { "desc" };
    if filter.sort_by != col {
        filter.sort_by = col.to_string();
        filter.sort_dir = primary_dir.to_string();
    } else if filter.sort_dir == primary_dir {
        filter.sort_dir = secondary_dir.to_string();
    } else {
        filter.sort_by = "seq".into();
        filter.sort_dir = "asc".into();
    }
}

/// The request a replay sends: byte for byte what went out, but for the headers the HTTP client
/// writes itself.
fn replay_request(entry: &NetworkEntry) -> Result<HttpRequest<Full<Bytes>>, String> {
    if let Some(reason) = replay_blocked(entry) {
        return Err(reason.into());
    }
    let Some(exact) = &entry.exact else {
        return Err("Cannot replay: the request was not captured whole".into());
    };
    let mut builder = HttpRequest::builder()
        .method(entry.method.as_str())
        .uri(exact.url.as_str());
    let mut has_ua = false;
    for (name, value) in &exact.headers {
        if name.starts_with(':')
            || name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("host")
        {
            continue;
        }
        has_ua |= name.eq_ignore_ascii_case("user-agent");
        builder = builder.header(name.as_str(), value.as_bytes());
    }
    if !has_ua {
        builder = builder.header(http::header::USER_AGENT, rong_rt::get_user_agent());
    }
    builder
        .body(Full::new(Bytes::from(exact.body.clone())))
        .map_err(|e| format!("Build replay request failed: {e}"))
}

fn spawn_request_replay(entry: &NetworkEntry) -> Result<String, String> {
    let http_req = replay_request(entry)?.map(|body| body.map_err(|never| match never {}).boxed());

    let owner = entry
        .owner
        .clone()
        .filter(|o| !o.is_empty())
        .unwrap_or_else(|| "inspector-replay".into());
    let short_target = if entry.path_display.is_empty() {
        entry.url.clone()
    } else {
        entry.path_display.clone()
    };
    let label_method = entry.method.clone();

    std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
        let options = RequestOptions::new().with_request_timeout(REPLAY_TIMEOUT);
        let outcome = tokio::time::timeout(
            REPLAY_TIMEOUT,
            lingxia_transfer::scope_network_owner(&owner, async move {
                // The tag takes the owner of the scope it is made in.
                let mut http_req = http_req;
                NetworkRequestTag::new(NetworkRequestKind::Fetch).insert_into(&mut http_req);
                let response = rong_rt::http::send_stream(http_req, options).await?;
                if let HttpBody::Stream(mut rx) = response.body {
                    let mut drained: usize = 0;
                    while let Some(chunk) = rx.recv().await {
                        match chunk {
                            Ok(bytes) => {
                                drained = drained.saturating_add(bytes.len());
                                if drained >= MAX_REPLAY_DRAIN_BYTES {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                Ok::<(), rong_rt::http::HttpError>(())
            }),
        )
        .await;
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                log::debug!(target: "lingxia::inspector", "replay request ended with error: {err}");
            }
            Err(_) => {
                log::debug!(target: "lingxia::inspector", "replay stream timed out after 30s");
            }
        }
    }));

    Ok(format!("Replaying {label_method} {short_target}"))
}

fn set_toast(ui: &mut UiState, text: &str) {
    ui.toast_seq += 1;
    ui.toast = Some((text.to_string(), ui.toast_seq, Instant::now() + TOAST_TTL));
}

fn push_loop(session: Arc<InspectorSession>, rx: Receiver<()>) {
    let mut last_push = Instant::now() - PUSH_THROTTLE;
    while session.alive.load(Ordering::Relaxed) {
        match session.next_toast_timeout() {
            Some(Duration::ZERO) => {
                session.push_snapshot();
                last_push = Instant::now();
                continue;
            }
            Some(wait) => match rx.recv_timeout(wait) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => {
                    if !session.alive.load(Ordering::Relaxed) {
                        break;
                    }
                    session.push_snapshot();
                    last_push = Instant::now();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => {
                if rx.recv().is_err() {
                    break;
                }
            }
        }
        while rx.try_recv().is_ok() {}
        if !session.alive.load(Ordering::Relaxed) {
            break;
        }
        let elapsed = last_push.elapsed();
        if elapsed < PUSH_THROTTLE {
            std::thread::sleep(PUSH_THROTTLE - elapsed);
            while rx.try_recv().is_ok() {}
        }
        if !session.alive.load(Ordering::Relaxed) {
            break;
        }
        session.push_snapshot();
        last_push = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::super::hub::ExactRequest;
    use super::*;

    #[test]
    fn a_replay_sends_what_went_out_not_what_is_shown() {
        let hub = InspectorHub::new_for_test();
        let url = format!("{}://api.local/v1?token=", "https");
        hub.ingest_network_event(json!({
            "type": "end",
            "id": 1,
            "method": "POST",
            "url": format!("{url}***"),
            "status": 200,
            "outcome": "completed",
            "requestHeaders": [["authorization", "***"]],
        }));
        let mut entry = hub.get_request("n-1").unwrap();
        assert!(replay_request(&entry).is_err());

        let body = br#"{ "b": 1.0, "a": "hi" }"#;
        entry.exact = Some(ExactRequest {
            url: format!("{url}hush"),
            headers: vec![
                ("authorization".into(), "Bearer hush".into()),
                ("content-length".into(), "3".into()),
                ("user-agent".into(), "app".into()),
            ],
            body: body.to_vec(),
            body_masked: false,
        });
        let request = replay_request(&entry).unwrap();
        assert_eq!(request.method(), "POST");
        assert_eq!(request.uri().query(), Some("token=hush"));
        assert_eq!(request.headers()["authorization"], "Bearer hush");
        assert_eq!(request.headers()["user-agent"], "app");
        assert!(!request.headers().contains_key("content-length"));
        let sent = futures::executor::block_on(request.into_body().collect())
            .unwrap()
            .to_bytes();
        assert_eq!(&sent[..], body);
    }
}
