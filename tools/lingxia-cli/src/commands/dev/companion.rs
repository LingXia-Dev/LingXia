use anyhow::{Context, Result, anyhow, bail};
use lingxia_control_protocol::{
    ControlError, ControlRequest, ControlResponse,
    dev_session::{
        DEV_COMPANION_PROTOCOL_VERSION, DevSessionEvent, DevSessionMessage,
        DevSessionPrepareParams, DevSessionPrepareResult, DevSessionRole, capabilities,
    },
    methods,
    mock::MockMode,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System};

use super::server::SessionLogWriter;
use crate::commands::template_provider;
use crate::config::AppEnv;

const PREPARE_REQUEST_ID: &str = "session-prepare";
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);
const PIPES_STOP_TIMEOUT: Duration = Duration::from_secs(2);
/// Requests a companion that stopped reading may leave waiting.
const REQUEST_QUEUE: usize = 64;
const STOP_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_FRAME_BYTES: usize = 1024 * 1024;
const MAX_EVENT_BATCH: usize = 512;

type PendingReplies = Arc<Mutex<HashMap<String, mpsc::Sender<ControlResponse>>>>;

/// Requests to a running companion, shared with the dev server: the
/// `session.companion.*` methods reach it through this.
#[derive(Debug)]
pub(crate) struct CompanionLink {
    /// To the thread that writes: a companion that stops reading holds up
    /// that one only. `None` once the session ends.
    frames: Mutex<Option<mpsc::SyncSender<ControlRequest>>>,
    pending: PendingReplies,
    capabilities: Vec<String>,
    next_id: AtomicU64,
}

impl CompanionLink {
    pub(crate) fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    pub(crate) fn supports(&self, capability: &str) -> bool {
        self.capabilities
            .iter()
            .any(|declared| declared == capability)
    }

    /// Send one request and wait for its response.
    pub(crate) fn request(
        &self,
        method: &str,
        params: Option<serde_json::Value>,
        timeout: Duration,
    ) -> std::result::Result<Option<serde_json::Value>, ControlError> {
        let id = format!("lingxia-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let (reply, answer) = mpsc::channel();
        lock(&self.pending).insert(id.clone(), reply);
        let request = ControlRequest {
            id: id.clone(),
            method: method.to_string(),
            params,
        };
        let refused = match lock(&self.frames).as_ref() {
            Some(frames) => match frames.try_send(request) {
                Ok(()) => None,
                Err(mpsc::TrySendError::Full(_)) => {
                    Some("the companion does not read what it is asked")
                }
                Err(mpsc::TrySendError::Disconnected(_)) => Some("the companion has stopped"),
            },
            None => Some("the companion has stopped"),
        };
        if let Some(reason) = refused {
            lock(&self.pending).remove(&id);
            return Err(control_error(
                lingxia_control_protocol::methods::session::companion::NOT_SENT,
                reason.into(),
            ));
        }
        match answer.recv_timeout(timeout) {
            Ok(ControlResponse {
                error: Some(error), ..
            }) => Err(error),
            Ok(ControlResponse { result, .. }) => Ok(result),
            Err(_) => {
                lock(&self.pending).remove(&id);
                Err(control_error(
                    lingxia_control_protocol::methods::session::companion::TIMEOUT,
                    format!(
                        "the companion did not answer {method} within {}s",
                        timeout.as_secs()
                    ),
                ))
            }
        }
    }
}

fn control_error(code: &str, message: String) -> ControlError {
    ControlError {
        code: code.to_string(),
        message,
        data: None,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug)]
pub(super) struct DevCompanion {
    child: Arc<Mutex<Option<Child>>>,
    link: Arc<CompanionLink>,
    stopping: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
    stdout_reader: Option<thread::JoinHandle<()>>,
    event_dispatcher: Option<thread::JoinHandle<()>>,
    monitor: Option<thread::JoinHandle<()>>,
    request_writer: Option<thread::JoinHandle<()>>,
    previous_env: Vec<(String, Option<OsString>)>,
}

impl DevCompanion {
    /// Starts the `companion` lifecycle of the template the project names, if any.
    /// `app_env` goes to the companion in `session.prepare`, so a companion
    /// with a local backend for `dev` can stay out of any other env.
    pub(super) fn start(
        project_root: &Path,
        app_env: AppEnv,
        stop_requested: Arc<AtomicBool>,
        writer: Arc<SessionLogWriter>,
    ) -> Result<Option<Self>> {
        let Some(template) = template_provider::resolve_project(project_root)? else {
            return Ok(None);
        };
        let Some(lifecycle) = template.manifest.companion.as_ref() else {
            return Ok(None);
        };
        let mut command = template_provider::lifecycle_command(&template, lifecycle, project_root)?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn().with_context(|| {
            format!(
                "Failed to start the development companion of template {}",
                template.manifest.name
            )
        })?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to open development companion stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Failed to read development companion stdout"))?;

        let (message_tx, message_rx) = mpsc::channel();
        let stdout_reader = thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match stdout.read_line(&mut line) {
                    Ok(0) => return,
                    Ok(_) if line.len() > MAX_FRAME_BYTES => {
                        let _ = message_tx.send(Err(anyhow!(
                            "Development companion protocol frame exceeds {MAX_FRAME_BYTES} bytes"
                        )));
                        return;
                    }
                    Ok(_) => {
                        let parsed = serde_json::from_str::<DevSessionMessage>(line.trim())
                            .context("Development companion sent an invalid protocol frame");
                        if message_tx.send(parsed).is_err() {
                            return;
                        }
                    }
                    Err(error) => {
                        let _ =
                            message_tx
                                .send(Err(error).context(
                                    "Failed to read development companion protocol frame",
                                ));
                        return;
                    }
                }
            }
        });

        let hello = match recv_message(&message_rx, &mut child, &stop_requested) {
            Ok(message) => message,
            Err(error) => {
                stop_child_tree(&mut child);
                return Err(error);
            }
        };
        let DevSessionMessage::Hello {
            version,
            role,
            capabilities: mut peer_capabilities,
            ..
        } = hello
        else {
            stop_child_tree(&mut child);
            bail!("Development companion must begin with a hello frame");
        };
        if version != DEV_COMPANION_PROTOCOL_VERSION {
            stop_child_tree(&mut child);
            bail!(
                "Unsupported development companion protocol version {version}; expected \
                 {DEV_COMPANION_PROTOCOL_VERSION}. Upgrade the template's companion with \
                 `lingxia template update`."
            );
        }
        if role != DevSessionRole::Companion {
            stop_child_tree(&mut child);
            bail!("Development companion hello must use the companion role");
        }
        if !peer_capabilities
            .iter()
            .any(|capability| capability == capabilities::REQUESTS)
        {
            stop_child_tree(&mut child);
            bail!("Development companion does not support session requests");
        }

        if let Err(error) = write_message(
            &mut stdin,
            &DevSessionMessage::Request(ControlRequest {
                id: PREPARE_REQUEST_ID.to_string(),
                method: methods::session::PREPARE.to_string(),
                // `lingxia dev --mock`, when given, and the session's env.
                params: serde_json::to_value(prepare_params(super::mocks::baseline(), app_env))
                    .ok(),
            }),
        ) {
            stop_child_tree(&mut child);
            return Err(error);
        }

        let response = match recv_message(&message_rx, &mut child, &stop_requested) {
            Ok(message) => message,
            Err(error) => {
                stop_child_tree(&mut child);
                return Err(error);
            }
        };
        let DevSessionMessage::Response(ControlResponse { id, result, error }) = response else {
            stop_child_tree(&mut child);
            bail!("Development companion must respond to session.prepare before sending events");
        };
        if id != PREPARE_REQUEST_ID {
            stop_child_tree(&mut child);
            bail!("Development companion returned an unexpected response id `{id}`");
        }
        if let Some(error) = error {
            stop_child_tree(&mut child);
            bail!(
                "Development companion preparation failed: {}",
                error.message
            );
        }
        let prepare: DevSessionPrepareResult = match result
            .ok_or_else(|| anyhow!("Development companion returned no session.prepare result"))
            .and_then(|result| {
                serde_json::from_value(result)
                    .context("Development companion returned an invalid session.prepare result")
            }) {
            Ok(prepare) => prepare,
            Err(error) => {
                stop_child_tree(&mut child);
                return Err(error);
            }
        };
        if !prepare.active {
            drop(stdin);
            stop_child_tree(&mut child);
            let _ = stdout_reader.join();
            return Ok(None);
        }
        if let Err(error) = validate_runtime_env(&prepare.runtime_env) {
            stop_child_tree(&mut child);
            return Err(error);
        }
        let previous_env = apply_runtime_env(&prepare.runtime_env);
        for capability in prepare.capabilities {
            if !peer_capabilities.contains(&capability) {
                peer_capabilities.push(capability);
            }
        }
        let pending: PendingReplies = Arc::new(Mutex::new(HashMap::new()));
        let (frames, requests) = mpsc::sync_channel(REQUEST_QUEUE);
        let request_writer = spawn_request_writer(stdin, requests, pending.clone());
        let link = Arc::new(CompanionLink {
            frames: Mutex::new(Some(frames)),
            pending: pending.clone(),
            capabilities: peer_capabilities,
            next_id: AtomicU64::new(1),
        });

        let stopping = Arc::new(AtomicBool::new(false));
        let failure = Arc::new(Mutex::new(None));
        let dispatcher_stopping = stopping.clone();
        let dispatcher_failure = failure.clone();
        let dispatcher_stop_requested = stop_requested.clone();
        let event_dispatcher = thread::spawn(move || {
            while let Ok(message) = message_rx.recv() {
                if dispatcher_stopping.load(Ordering::Acquire) {
                    return;
                }
                let result = message.and_then(|message| match message {
                    DevSessionMessage::EventBatch { events } => {
                        validate_events(&events)?;
                        writer.append_events(&events)
                    }
                    DevSessionMessage::Response(response) => {
                        // An answer nobody waits for any more timed out.
                        if let Some(reply) = lock(&pending).remove(&response.id) {
                            let _ = reply.send(response);
                        }
                        Ok(())
                    }
                    _ => Err(anyhow!(
                        "Development companion sent a frame other than events or responses \
                         after preparation"
                    )),
                });
                if let Err(error) = result {
                    if !dispatcher_stopping.load(Ordering::Acquire) {
                        set_failure(&dispatcher_failure, format!("{error:#}"));
                        dispatcher_stop_requested.store(true, Ordering::Release);
                    }
                    return;
                }
            }
            if !dispatcher_stopping.load(Ordering::Acquire) {
                set_failure(
                    &dispatcher_failure,
                    "Development companion closed its protocol stream".to_string(),
                );
                dispatcher_stop_requested.store(true, Ordering::Release);
            }
        });

        println!("  ✓ Development integration ready");
        let child = Arc::new(Mutex::new(Some(child)));
        let monitor = spawn_monitor(
            child.clone(),
            stopping.clone(),
            failure.clone(),
            stop_requested,
        );
        Ok(Some(Self {
            child,
            link,
            stopping,
            failure,
            stdout_reader: Some(stdout_reader),
            event_dispatcher: Some(event_dispatcher),
            monitor: Some(monitor),
            request_writer: Some(request_writer),
            previous_env,
        }))
    }

    fn failure(&self) -> Option<String> {
        self.failure.lock().ok().and_then(|failure| failure.clone())
    }

    pub(super) fn link(&self) -> Arc<CompanionLink> {
        self.link.clone()
    }
}

impl Drop for DevCompanion {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // Closes the companion's stdin, once nothing is left to write.
        lock(&self.link.frames).take();
        if let Ok(mut child) = self.child.lock()
            && let Some(child) = child.as_mut()
        {
            stop_child_tree(child);
        }
        // A process the companion left behind may hold its pipes; who reads or writes them is
        // not waited for then.
        let deadline = Instant::now() + PIPES_STOP_TIMEOUT;
        for thread in [
            self.stdout_reader.take(),
            self.event_dispatcher.take(),
            self.request_writer.take(),
        ]
        .into_iter()
        .flatten()
        {
            while !thread.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
        if let Some(monitor) = self.monitor.take() {
            let _ = monitor.join();
        }
        restore_runtime_env(&self.previous_env);
    }
}

pub(super) fn finish(result: Result<()>, companion: Option<&DevCompanion>) -> Result<()> {
    if let Some(message) = companion.and_then(DevCompanion::failure) {
        return Err(anyhow!(message));
    }
    result
}

fn recv_message(
    receiver: &mpsc::Receiver<Result<DevSessionMessage>>,
    child: &mut Child,
    stop_requested: &AtomicBool,
) -> Result<DevSessionMessage> {
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    loop {
        if stop_requested.load(Ordering::Acquire) {
            bail!("Development companion startup cancelled");
        }
        if let Some(status) = child.try_wait()? {
            bail!("Development companion exited during preparation: {status}");
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            bail!("Timed out waiting for the development companion");
        }
        match receiver.recv_timeout(remaining.min(Duration::from_millis(100))) {
            Ok(message) => return message,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                bail!("Development companion closed its protocol stream during preparation")
            }
        }
    }
}

/// Writes what [`CompanionLink::request`] asks for, but nothing whose caller
/// has given up by its turn.
fn spawn_request_writer(
    mut stdin: ChildStdin,
    requests: mpsc::Receiver<ControlRequest>,
    pending: PendingReplies,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for request in requests {
            let id = request.id.clone();
            if !lock(&pending).contains_key(&id) {
                continue;
            }
            if let Err(error) = write_message(&mut stdin, &DevSessionMessage::Request(request))
                && let Some(reply) = lock(&pending).remove(&id)
            {
                let _ = reply.send(ControlResponse {
                    id,
                    result: None,
                    error: Some(control_error("companion_unavailable", format!("{error:#}"))),
                });
            }
        }
    })
}

fn write_message(stdin: &mut ChildStdin, message: &DevSessionMessage) -> Result<()> {
    serde_json::to_writer(&mut *stdin, message)
        .context("Failed to encode development companion protocol frame")?;
    stdin
        .write_all(b"\n")
        .context("Failed to write development companion protocol frame")?;
    stdin
        .flush()
        .context("Failed to flush development companion protocol frame")
}

fn validate_events(events: &[DevSessionEvent]) -> Result<()> {
    if events.len() > MAX_EVENT_BATCH {
        bail!("Development companion event batch exceeds {MAX_EVENT_BATCH} entries");
    }
    for event in events {
        if event.origin.trim().is_empty() {
            bail!("Development companion event origin cannot be empty");
        }
        if event.kind.trim().is_empty() {
            bail!("Development companion event kind cannot be empty");
        }
        if event.kind == lingxia_control_protocol::dev_session::event_kinds::LOG {
            event
                .as_log()
                .context("Development companion sent an invalid log event")?;
        }
    }
    Ok(())
}

fn set_failure(failure: &Mutex<Option<String>>, message: String) {
    if let Ok(mut failure) = failure.lock()
        && failure.is_none()
    {
        *failure = Some(message);
    }
}

fn validate_runtime_env(values: &BTreeMap<String, String>) -> Result<()> {
    for (name, value) in values {
        let mut chars = name.chars();
        let valid_name = chars
            .next()
            .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
            && chars.all(|character| character == '_' || character.is_ascii_alphanumeric());
        if !valid_name {
            bail!("Development companion returned invalid environment variable name `{name}`");
        }
        if value.contains('\0') {
            bail!("Development companion returned an invalid value for `{name}`");
        }
    }
    Ok(())
}

/// The `session.prepare` params of a session with this `--mock` baseline
/// and env.
fn prepare_params(mock: Option<MockMode>, app_env: AppEnv) -> DevSessionPrepareParams {
    DevSessionPrepareParams {
        mock,
        env: app_env.as_str().to_string(),
    }
}

fn apply_runtime_env(values: &BTreeMap<String, String>) -> Vec<(String, Option<OsString>)> {
    let previous = values
        .keys()
        .map(|name| (name.clone(), std::env::var_os(name)))
        .collect::<Vec<_>>();
    for (name, value) in values {
        // The supervised participant starts before runtime threads or child
        // processes and restoration happens after all of them have stopped.
        unsafe { std::env::set_var(name, value) };
    }
    previous
}

fn restore_runtime_env(previous: &[(String, Option<OsString>)]) {
    for (name, value) in previous {
        // Dev execution has joined its children and server threads before this
        // guard is dropped, so process-environment mutation is isolated here.
        unsafe {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

fn spawn_monitor(
    child: Arc<Mutex<Option<Child>>>,
    stopping: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
    stop_requested: Arc<AtomicBool>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        loop {
            if stopping.load(Ordering::Acquire) {
                return;
            }
            let status = child.lock().ok().and_then(|mut child| {
                child
                    .as_mut()
                    .and_then(|child| child.try_wait().ok().flatten())
            });
            if let Some(status) = status {
                if !stopping.load(Ordering::Acquire) {
                    set_failure(
                        &failure,
                        format!(
                            "Development companion stopped while the dev session was active: {status}"
                        ),
                    );
                    stop_requested.store(true, Ordering::Release);
                }
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    })
}

fn stop_child_tree(child: &mut Child) {
    let root_pid = sysinfo::Pid::from_u32(child.id());
    let Ok(mut system) = System::new() else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut tree = HashSet::from([root_pid]);
    loop {
        let before = tree.len();
        for (pid, process) in system.processes() {
            if process
                .parent()
                .is_some_and(|parent| tree.contains(&parent))
            {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            break;
        }
    }

    let deadline = Instant::now() + STOP_TIMEOUT;
    let mut child_exited = false;
    while Instant::now() < deadline {
        if child.try_wait().ok().flatten().is_some() {
            child_exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    system.refresh_processes(ProcessesToUpdate::All, true);
    for pid in tree.iter().copied().filter(|pid| *pid != root_pid) {
        if let Some(process) = system.process(pid) {
            process.kill();
        }
    }
    if !child_exited {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingxia_control_protocol::dev_session::{DevSessionLog, DevSessionLogLevel};
    #[cfg(unix)]
    use std::fs;

    #[test]
    fn prepare_result_has_only_generic_runtime_environment() {
        let result: DevSessionPrepareResult = serde_json::from_str(
            r#"{"active":true,"runtime_env":{"EXAMPLE_ENDPOINT":"http://127.0.0.1:1"}}"#,
        )
        .unwrap();
        assert!(result.active);
        assert_eq!(result.runtime_env["EXAMPLE_ENDPOINT"], "http://127.0.0.1:1");
    }

    #[test]
    fn event_validation_accepts_dynamic_log_origins() {
        let event = DevSessionEvent::log(
            123,
            "service.api",
            DevSessionLog {
                level: DevSessionLogLevel::Info,
                appid: None,
                path: None,
                target: Some("request".to_string()),
                message: "ready".to_string(),
                attributes: BTreeMap::from([(
                    "request.id".to_string(),
                    serde_json::json!("req-1"),
                )]),
            },
        )
        .unwrap();
        validate_events(&[event]).unwrap();
    }

    #[test]
    fn event_validation_rejects_empty_origin() {
        let event = DevSessionEvent {
            timestamp_ms: 123,
            origin: String::new(),
            kind: "log".to_string(),
            data: serde_json::json!({"level":"info","message":"hello"}),
        };
        assert!(validate_events(&[event]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn supervised_protocol_appends_events_to_the_session() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let _home = template_provider::test_support::use_home(home.path());
        let script = concat!(
            "printf '%s\\n' '{\"type\":\"hello\",\"version\":3,\"role\":\"companion\",",
            "\"capabilities\":[\"requests\",\"events.log\"]}'; ",
            "IFS= read -r request; ",
            "printf '%s\\n' '{\"type\":\"response\",\"id\":\"session-prepare\",",
            "\"result\":{\"active\":true,\"runtime_env\":{}}}'; ",
            "printf '%s\\n' '{\"type\":\"event_batch\",\"events\":[{",
            "\"timestamp_ms\":123,\"origin\":\"service.api\",\"kind\":\"log\",",
            "\"data\":{\"level\":\"info\",\"message\":\"hello\"}}]}'; ",
            "while IFS= read -r line; do :; done"
        );
        template_provider::test_support::install(
            home.path(),
            root.path(),
            &[("companion", script)],
        );

        let session = super::super::log_store::create_session(root.path()).unwrap();
        let writer = Arc::new(SessionLogWriter::new(&session).unwrap());
        let stop_requested = Arc::new(AtomicBool::new(false));
        let companion = DevCompanion::start(root.path(), AppEnv::Dev, stop_requested, writer)
            .unwrap()
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        let line = loop {
            let line = fs::read_to_string(&session.log_file).unwrap_or_default();
            if line.ends_with('\n') {
                break line;
            }
            assert!(Instant::now() < deadline, "session event was not persisted");
            thread::sleep(Duration::from_millis(10));
        };
        let event: DevSessionEvent = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(event.origin, "service.api");
        assert_eq!(event.as_log().unwrap().unwrap().message, "hello");
        drop(companion);
    }

    #[test]
    fn prepare_params_name_the_session_env() {
        assert_eq!(
            serde_json::to_value(prepare_params(None, AppEnv::Dev)).unwrap(),
            serde_json::json!({ "env": "dev" })
        );
        assert_eq!(
            serde_json::to_value(prepare_params(Some(MockMode::None), AppEnv::Prod)).unwrap(),
            serde_json::json!({ "mock": "none", "env": "prod" })
        );
    }

    /// Install a companion under `root` that records its `session.prepare`
    /// request in `root/prepare.json` and answers it with `result`.
    #[cfg(unix)]
    fn recording_companion(root: &Path, home: &Path, result: &str) -> std::path::PathBuf {
        let recorded = root.join("prepare.json");
        let script = format!(
            "printf '%s\\n' '{{\"type\":\"hello\",\"version\":3,\"role\":\"companion\",\
             \"capabilities\":[\"requests\"]}}'; \
             IFS= read -r request; \
             printf '%s\\n' \"$request\" > '{}.tmp' && mv '{0}.tmp' '{0}'; \
             printf '%s\\n' '{{\"type\":\"response\",\"id\":\"session-prepare\",\"result\":{result}}}'; \
             while IFS= read -r line; do :; done",
            recorded.display()
        );
        template_provider::test_support::install(home, root, &[("companion", &script)]);
        recorded
    }

    #[cfg(unix)]
    fn recorded_prepare(recorded: &Path) -> serde_json::Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(text) = fs::read_to_string(recorded) {
                return serde_json::from_str(text.trim()).unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "session.prepare was not recorded"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(unix)]
    #[test]
    fn session_prepare_tells_the_companion_the_env() {
        for env in [AppEnv::Dev, AppEnv::Prod] {
            let root = tempfile::tempdir().unwrap();
            let home = tempfile::tempdir().unwrap();
            let _home = template_provider::test_support::use_home(home.path());
            let recorded = recording_companion(root.path(), home.path(), r#"{"active":true}"#);
            let session = super::super::log_store::create_session(root.path()).unwrap();
            let writer = Arc::new(SessionLogWriter::new(&session).unwrap());
            let companion =
                DevCompanion::start(root.path(), env, Arc::new(AtomicBool::new(false)), writer)
                    .unwrap()
                    .unwrap();
            let request = recorded_prepare(&recorded);
            assert_eq!(request["method"], "session.prepare");
            assert_eq!(request["params"]["env"], env.as_str());
            drop(companion);
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_inactive_companion_sets_no_runtime_env() {
        const NAME: &str = "LINGXIA_TEST_INACTIVE_COMPANION_ENDPOINT";
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let _home = template_provider::test_support::use_home(home.path());
        let recorded = recording_companion(
            root.path(),
            home.path(),
            &format!(r#"{{"active":false,"runtime_env":{{"{NAME}":"http://127.0.0.1:1/x"}}}}"#),
        );
        let session = super::super::log_store::create_session(root.path()).unwrap();
        let writer = Arc::new(SessionLogWriter::new(&session).unwrap());
        let companion = DevCompanion::start(
            root.path(),
            AppEnv::Prod,
            Arc::new(AtomicBool::new(false)),
            writer,
        )
        .unwrap();
        assert!(companion.is_none());
        assert_eq!(recorded_prepare(&recorded)["params"]["env"], "prod");
        assert!(std::env::var_os(NAME).is_none());
    }

    /// A companion from before `env` speaks version 2 and is refused at its
    /// hello, before any `session.prepare` could start a local backend.
    #[cfg(unix)]
    #[test]
    fn a_companion_that_predates_the_env_fails_the_hello() {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let _home = template_provider::test_support::use_home(home.path());
        let recorded = root.path().join("prepare.json");
        let script = format!(
            "printf '%s\\n' '{{\"type\":\"hello\",\"version\":2,\"role\":\"companion\",\
             \"capabilities\":[\"requests\"]}}'; \
             IFS= read -r request && printf '%s\\n' \"$request\" > '{}'",
            recorded.display()
        );
        template_provider::test_support::install(
            home.path(),
            root.path(),
            &[("companion", &script)],
        );
        let session = super::super::log_store::create_session(root.path()).unwrap();
        let writer = Arc::new(SessionLogWriter::new(&session).unwrap());
        let error = DevCompanion::start(
            root.path(),
            AppEnv::Prod,
            Arc::new(AtomicBool::new(false)),
            writer,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Unsupported development companion protocol version 2; expected 3"),
            "{error:#}"
        );
        assert!(
            !recorded.exists(),
            "no session.prepare reached the old companion"
        );
    }

    /// The host platforms (`lingxia dev -p macos --env prod`) and the Runner
    /// start their server through different entry points; both forward the
    /// session's env to the companion.
    #[cfg(unix)]
    #[test]
    fn host_and_runner_servers_forward_the_env_to_the_companion() {
        type Start = fn(&Path, AppEnv) -> Result<super::super::server::DevServerHandle>;
        let host: Start = |root, env| {
            super::super::server::start_server_fixed_with_stop(
                root,
                "127.0.0.1",
                "macos",
                env,
                Arc::new(AtomicBool::new(false)),
                None,
            )
        };
        let runner: Start = |root, env| {
            super::super::server::start_server_fixed_with_roots(
                root,
                root,
                "127.0.0.1",
                "runner",
                env,
                Arc::new(AtomicBool::new(false)),
                None,
            )
        };
        for (path, start) in [("host", host), ("runner", runner)] {
            for env in [AppEnv::Dev, AppEnv::Prod] {
                let root = tempfile::tempdir().unwrap();
                let home = tempfile::tempdir().unwrap();
                let _home = template_provider::test_support::use_home(home.path());
                let recorded = recording_companion(root.path(), home.path(), r#"{"active":true}"#);
                let server = start(root.path(), env).unwrap();
                assert_eq!(
                    recorded_prepare(&recorded)["params"]["env"],
                    env.as_str(),
                    "{path} --env {env}"
                );
                server.stop().unwrap();
            }
        }
    }
}
