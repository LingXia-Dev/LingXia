//! Shown answers: the real dialog appears and the dev session's operator
//! answers it on screen.
//!
//! The first operator use of a spec attempt claims a token for it (the
//! lease). Each shown booking is bound to the app and the attempt; the
//! [`Presenting`] presenter arms it with the dev session right before the
//! platform presents, and verifies the call's outcome against the answer. The
//! attempt's finalizer ([`finalize`]) classifies every answer, cancels and
//! settles what is open, and removes what the attempt created.

use lingxia_control_protocol::methods::session::companion::NOT_SENT;
use lingxia_control_protocol::methods::session::operator::{self as method, code};
use lingxia_control_protocol::presentation::{
    self as wire, ClaimResult, CompleteResult, DocumentCreated, DriveReport, DriveStatus,
    PresentResult, SettleResult, ShownAnswerShape, WireOutcome, WireShown,
};
use lingxia_control_protocol::system_dialog::{KINDS, OperatorDoctor, OperatorState};
use lingxia_platform::dialog_scope::DialogOutcome;
use lingxia_platform::system_answer::{
    self as edge, Armed, Booking, BoxFuture, CancelReason, Owner, Presentation, Presenter,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, RwLock, Weak};
use std::time::Duration;

/// One call to the dev session during the attempt finalizer.
const CLEANUP_CALL: Duration = Duration::from_secs(4);
/// `ensure` may wait for a first build of the operator.
pub(crate) const ENSURE_TIMEOUT_MS: u64 = 600_000;

/// A refusal, as the JS caller sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub code: &'static str,
    pub message: String,
}

impl Refusal {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    fn arg(message: impl Into<String>) -> Self {
        Self::new(crate::error::E_INVALID_ARG, message)
    }
    fn state(message: impl Into<String>) -> Self {
        Self::new(crate::error::E_INVALID_STATE, message)
    }
    fn unsupported(message: impl Into<String>) -> Self {
        Self::new(crate::error::E_NOT_SUPPORTED, message)
    }
}

impl From<Refusal> for rong::RongJSError {
    fn from(refusal: Refusal) -> Self {
        crate::error::coded(refusal.code, refusal.message).into()
    }
}

// --------------------------------- link ---------------------------------

/// A failed request, as the dev session answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkError {
    pub code: String,
    pub message: String,
}

/// The dev session connection.
pub(crate) trait Link: Send + Sync {
    fn call(
        &self,
        method: &'static str,
        params: Value,
    ) -> BoxFuture<'static, Result<Value, LinkError>>;
    /// Sent without waiting for the answer.
    fn notify(&self, method: &'static str, params: Value);
    /// Bumps on every dev reconnect.
    fn epoch(&self) -> u64;
}

struct Upstream;

impl Link for Upstream {
    fn call(
        &self,
        method: &'static str,
        params: Value,
    ) -> BoxFuture<'static, Result<Value, LinkError>> {
        Box::pin(async move {
            let Some(upstream) = lingxia_network_dev::companion::upstream() else {
                return Err(LinkError {
                    code: NOT_SENT.to_string(),
                    message: "this host has no dev session connection (`lingxia dev`)".into(),
                });
            };
            upstream(method, params).await.map_err(|error| LinkError {
                code: error.code,
                message: error.message,
            })
        })
    }

    fn notify(&self, method: &'static str, params: Value) {
        let call = self.call(method, params);
        // The upstream future needs no runtime of its own; this must not wait on the caller's.
        let _ = std::thread::Builder::new()
            .name("lingxia-system-dialog-notify".into())
            .spawn(move || {
                if let Err(error) = futures::executor::block_on(call) {
                    log::warn!("{method}: {}", error.message);
                }
            });
    }

    fn epoch(&self) -> u64 {
        lingxia_network_dev::companion::epoch()
    }
}

static LINK: LazyLock<RwLock<Arc<dyn Link>>> = LazyLock::new(|| RwLock::new(Arc::new(Upstream)));

fn link() -> Arc<dyn Link> {
    LINK.read().unwrap_or_else(|p| p.into_inner()).clone()
}

#[cfg(test)]
pub(crate) fn set_link(next: Arc<dyn Link>) {
    *LINK.write().unwrap_or_else(|p| p.into_inner()) = next;
}

/// The JS code for what the dev session answered; its message leads with
/// the CLI's exit-code slug, which JS does not need.
pub(crate) fn refusal(error: &LinkError) -> Refusal {
    let message = match error.message.find("): ") {
        Some(at) if error.message.starts_with('(') => &error.message[at + 3..],
        _ => error.message.as_str(),
    };
    let code = match error.code.as_str() {
        code::UNAVAILABLE | "unsupported" | NOT_SENT => crate::error::E_NOT_SUPPORTED,
        "timeout" | "request_timeout" => crate::error::E_TIMEOUT,
        "usage" => crate::error::E_INVALID_ARG,
        "not_found" => crate::error::E_NOT_FOUND,
        code::START_FAILED
        | code::BUSY
        | code::MISMATCH
        | code::RUN_UNKNOWN
        | code::TOKEN_SUPERSEDED
        | code::TOKEN_STALE
        | code::DIALOG_PRESENT
        | code::DIALOG_NOT_OWNED
        | code::RESERVED
        | code::CLEANUP_FAILED
        | "stale"
        | "permission"
        | "connection_lost" => crate::error::E_INVALID_STATE,
        _ => crate::error::E_INTERNAL,
    };
    Refusal::new(code, message)
}

async fn call<T: serde::de::DeserializeOwned>(
    method: &'static str,
    params: Value,
) -> Result<T, Refusal> {
    let value = link().call(method, params).await.map_err(|e| refusal(&e))?;
    serde_json::from_value(value).map_err(|err| {
        Refusal::new(
            crate::error::E_NOT_SUPPORTED,
            format!("the dev session answered {method} in a form this app does not know: {err}"),
        )
    })
}

// ------------------------------- platform -------------------------------

#[cfg(test)]
static TEST_PLATFORM: Mutex<Option<&'static str>> = Mutex::new(None);

#[cfg(test)]
pub(crate) fn set_platform(platform: Option<&'static str>) {
    *TEST_PLATFORM.lock().unwrap() = platform;
}

fn platform() -> &'static str {
    #[cfg(test)]
    if let Some(platform) = *TEST_PLATFORM.lock().unwrap() {
        return platform;
    }
    lingxia_platform::os_id()
}

// ------------------------------- run scope ------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Lease {
    attempt: u64,
    epoch: u64,
    token: String,
}

/// The system dialog side of one host run.
pub(crate) struct SystemRunScope {
    run_id: String,
    admit: Box<dyn Fn() -> Result<Option<u64>, String> + Send + Sync>,
    live: Box<dyn Fn() -> bool + Send + Sync>,
    emit: Box<dyn Fn(Value) + Send + Sync>,
    /// One claim at a time; concurrent first uses share it.
    claiming: tokio::sync::Mutex<()>,
    lease: Mutex<Option<Lease>>,
    /// A successful `systemDialogs("ensure")`.
    prepared: AtomicBool,
    finalizing: tokio::sync::Mutex<HashSet<u64>>,
}

static RUNS: LazyLock<Mutex<HashMap<String, Weak<SystemRunScope>>>> =
    LazyLock::new(Default::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

impl SystemRunScope {
    pub(crate) fn new(
        run_id: String,
        admit: impl Fn() -> Result<Option<u64>, String> + Send + Sync + 'static,
        live: impl Fn() -> bool + Send + Sync + 'static,
        emit: impl Fn(Value) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let scope = Arc::new(Self {
            run_id: run_id.clone(),
            admit: Box::new(admit),
            live: Box::new(live),
            emit: Box::new(emit),
            claiming: tokio::sync::Mutex::new(()),
            lease: Mutex::new(None),
            prepared: AtomicBool::new(false),
            finalizing: tokio::sync::Mutex::new(HashSet::new()),
        });
        lock(&RUNS).insert(run_id, Arc::downgrade(&scope));
        scope
    }

    /// The open attempt; `0` outside any.
    pub(crate) fn attempt(&self) -> Result<u64, Refusal> {
        if !(self.live)() {
            return Err(Refusal::state("this automation run has ended"));
        }
        (self.admit)()
            .map(|attempt| attempt.unwrap_or(0))
            .map_err(Refusal::state)
    }

    /// The attempt is still the open one: checked after every await.
    fn still(&self, attempt: u64) -> Result<(), Refusal> {
        match self.attempt() {
            Ok(open) if open == attempt => Ok(()),
            _ => Err(Refusal::state("the test that made this call has ended")),
        }
    }

    pub(crate) fn owner(&self, appid: &str) -> Result<Owner, Refusal> {
        Ok(Owner::attempt(appid, self.run_id.clone(), self.attempt()?))
    }

    /// The attempt's token, claimed on its first operator use.
    async fn lease(&self, attempt: u64) -> Result<Lease, Refusal> {
        let _claim = self.claiming.lock().await;
        let epoch = link().epoch();
        if let Some(lease) = lock(&self.lease).clone()
            && lease.attempt == attempt
            && lease.epoch == epoch
        {
            return Ok(lease);
        }
        *lock(&self.lease) = None;
        let claimed: ClaimResult = call(
            method::CLAIM,
            json!({ "runId": self.run_id, "attempt": attempt, "runtimeEpoch": epoch }),
        )
        .await?;
        self.still(attempt)?;
        let lease = Lease {
            attempt,
            epoch,
            token: claimed.token,
        };
        *lock(&self.lease) = Some(lease.clone());
        Ok(lease)
    }

    /// `lease` is the attempt's current one, on the current connection.
    fn holds(&self, attempt: u64, token: &str) -> bool {
        self.still(attempt).is_ok()
            && lock(&self.lease).as_ref().is_some_and(|lease| {
                lease.attempt == attempt && lease.token == token && lease.epoch == link().epoch()
            })
    }
}

fn scope_of(run_id: &str) -> Option<Arc<SystemRunScope>> {
    lock(&RUNS).get(run_id).and_then(Weak::upgrade)
}

// ----------------------------- shown answers ----------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum ShownSpec {
    Save { name: Option<String> },
    Open { document: Document },
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ShownState {
    Booked,
    Arming,
    ArmFailed(String),
    Revoked,
    Incomplete(String),
    Presented,
    Completed,
    Verified,
    Mismatch(String),
}

struct ShownAnswer {
    run_id: String,
    attempt: u64,
    appid: String,
    kind: &'static str,
    spec: ShownSpec,
    token: String,
    state: ShownState,
    request: Value,
    request_id: Option<String>,
    drive: Option<DriveReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Document {
    id: String,
    name: String,
    grant: String,
}

/// What one attempt made.
#[derive(Default)]
struct AttemptState {
    shown: Vec<u64>,
    documents: Vec<Document>,
    /// `(appid, grant)` of every document a shown save created.
    saved: Vec<(String, String)>,
}

#[derive(Default)]
struct Table {
    shown: HashMap<u64, ShownAnswer>,
    attempts: HashMap<(String, u64), AttemptState>,
}

static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(Default::default);
/// Held across booking at the edge and recording it here, so a presentation
/// that takes the booking at once, or a finalizer closing the attempt, still
/// finds it. Never taken under the edge's registry lock, which `authorize`
/// runs under.
static BOOKING: Mutex<()> = Mutex::new(());

fn table() -> MutexGuard<'static, Table> {
    lock(&TABLE)
}

fn kind_of(kind: &str) -> Option<&'static str> {
    KINDS.iter().copied().find(|known| *known == kind)
}

/// A booked answer: path strings only.
pub(crate) fn parse_booked(
    kind: &str,
    raw: Value,
) -> Result<(&'static str, edge::SystemDialogAnswer), Refusal> {
    let kind = kind_of(kind)
        .ok_or_else(|| Refusal::arg(format!("system.answer: unknown dialog kind `{kind}`")))?;
    if raw
        .get("files")
        .and_then(Value::as_array)
        .is_some_and(|files| files.iter().any(Value::is_object))
    {
        return Err(Refusal::arg(
            "system.answer: a SystemDocument answers only a shown pick ({ shown: true }); a booked answer takes paths",
        ));
    }
    let answer =
        serde_json::from_value(raw).map_err(|e| Refusal::arg(format!("system.answer: {e}")))?;
    Ok((kind, answer))
}

/// The shown answer `raw` asks for, if this platform's operator can carry it out.
fn parse_shown(kind: &'static str, raw: &Value) -> Result<ShownSpec, Refusal> {
    let platform = platform();
    let Some(row) = wire::support(platform, kind) else {
        return Err(Refusal::unsupported(format!(
            "{platform} answers no `{kind}` dialog"
        )));
    };
    let Some(fields) = raw.as_object() else {
        return Err(Refusal::arg("system.answer: the answer must be an object"));
    };
    for key in fields.keys() {
        match key.as_str() {
            "files" | "cancel" => {}
            "denied" | "overLimit" | "text" | "data" => {
                return Err(Refusal::unsupported(format!(
                    "system.answer: `{key}` cannot be shown: a real dialog cannot be made to give it"
                )));
            }
            other => {
                return Err(Refusal::arg(format!(
                    "system.answer: unknown field `{other}`"
                )));
            }
        }
    }
    if row.shown.is_empty() {
        return Err(Refusal::unsupported(format!(
            "a shown `{kind}` answer is not supported on {platform}; book it without `shown`"
        )));
    }
    let shape = |wanted: ShownAnswerShape| -> Result<(), Refusal> {
        if row.shown.contains(&wanted) {
            Ok(())
        } else {
            Err(Refusal::unsupported(format!(
                "{platform} cannot show this `{kind}` answer ({wanted:?})"
            )))
        }
    };
    let files = match fields.get("files") {
        None => Vec::new(),
        Some(Value::Array(files)) => files.clone(),
        Some(_) => return Err(Refusal::arg("system.answer: `files` must be an array")),
    };
    match fields.get("cancel") {
        None | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => {
            if !files.is_empty() {
                return Err(Refusal::arg(
                    "system.answer: a cancel answers with no files",
                ));
            }
            shape(ShownAnswerShape::Cancel)?;
            return Ok(ShownSpec::Cancel);
        }
        Some(_) => return Err(Refusal::arg("system.answer: `cancel` must be a boolean")),
    }
    if files.len() > 1 {
        return Err(Refusal::arg(
            "system.answer: a shown answer names at most one file",
        ));
    }
    match kind {
        "pick.saveFile" => match files.first() {
            None => {
                shape(ShownAnswerShape::SaveSuggested)?;
                Ok(ShownSpec::Save { name: None })
            }
            Some(Value::String(name)) => {
                wire::check_name(name)
                    .map_err(|why| Refusal::arg(format!("system.answer: {why}")))?;
                if !row.shown.contains(&ShownAnswerShape::SaveNamedAsSuggested) {
                    shape(ShownAnswerShape::SaveNamed)?;
                }
                Ok(ShownSpec::Save {
                    name: Some(name.clone()),
                })
            }
            Some(_) => Err(Refusal::arg(
                "system.answer: a shown save takes a file name",
            )),
        },
        "pick.file.readwrite" => {
            let Some(document) = files.first() else {
                return Err(Refusal::arg(
                    "system.answer: a shown pick names one document from t.app.system.documents.create",
                ));
            };
            let (Some(id), Some(name)) = (
                document.get("id").and_then(Value::as_str),
                document.get("name").and_then(Value::as_str),
            ) else {
                return Err(Refusal::arg(
                    "system.answer: a shown pick takes a SystemDocument, never a path",
                ));
            };
            shape(ShownAnswerShape::OpenOne)?;
            Ok(ShownSpec::Open {
                document: Document {
                    id: id.to_string(),
                    name: name.to_string(),
                    grant: String::new(),
                },
            })
        }
        _ => Err(Refusal::unsupported(format!(
            "a shown `{kind}` answer is not supported"
        ))),
    }
}

/// Book a shown answer for the attempt; the app's next `kind` dialog of `appid` uses it.
pub(crate) async fn book(
    scope: Option<&Arc<SystemRunScope>>,
    appid: &str,
    kind: &str,
    raw: Value,
) -> Result<u64, Refusal> {
    let kind = kind_of(kind)
        .ok_or_else(|| Refusal::arg(format!("system.answer: unknown dialog kind `{kind}`")))?;
    let mut spec = parse_shown(kind, &raw)?;
    let Some(scope) = scope.filter(|scope| scope.prepared.load(Ordering::SeqCst)) else {
        return Err(Refusal::state(
            "shown answers need `requires: { systemDialogs: true }` on the test: the operator is prepared before the test, outside its deadline",
        ));
    };
    let attempt = scope.attempt()?;
    if attempt == 0 {
        return Err(Refusal::state(
            "a shown answer belongs to a test: book it inside one",
        ));
    }
    if let ShownSpec::Open { document } = &mut spec {
        *document = own_document(&scope.run_id, attempt, &document.id, &document.name)?;
    }
    let lease = scope.lease(attempt).await?;
    scope.still(attempt)?;
    let owner = Owner::attempt(appid, scope.run_id.clone(), attempt);
    let _booking = lock(&BOOKING);
    let id = edge::book(kind, owner, Booking::Shown)
        .map_err(|_| Refusal::state("the test that booked this answer has ended"))?;
    let mut table = table();
    table.shown.insert(
        id,
        ShownAnswer {
            run_id: scope.run_id.clone(),
            attempt,
            appid: appid.to_string(),
            kind,
            spec,
            token: lease.token,
            state: ShownState::Booked,
            request: Value::Null,
            request_id: None,
            drive: None,
        },
    );
    table
        .attempts
        .entry((scope.run_id.clone(), attempt))
        .or_default()
        .shown
        .push(id);
    Ok(id)
}

/// A document this attempt created; a copied or forged one is refused.
fn own_document(run_id: &str, attempt: u64, id: &str, name: &str) -> Result<Document, Refusal> {
    table()
        .attempts
        .get(&(run_id.to_string(), attempt))
        .and_then(|state| state.documents.iter().find(|doc| doc.id == id && doc.name == name))
        .cloned()
        .ok_or_else(|| {
            Refusal::state(format!(
                "document {name:?} was not created by this test: create it with t.app.system.documents.create in the test that uses it"
            ))
        })
}

// ------------------------------- documents ------------------------------

async fn document_attempt(scope: &SystemRunScope) -> Result<(u64, Lease), Refusal> {
    if !wire::supports_documents(platform()) {
        return Err(Refusal::unsupported(format!(
            "{} has no fixture documents for system pickers",
            platform()
        )));
    }
    if !scope.prepared.load(Ordering::SeqCst) {
        return Err(Refusal::state(
            "documents need `requires: { systemDialogs: true }` on the test",
        ));
    }
    let attempt = scope.attempt()?;
    if attempt == 0 {
        return Err(Refusal::state(
            "a document belongs to a test: create it inside one",
        ));
    }
    let lease = scope.lease(attempt).await?;
    Ok((attempt, lease))
}

pub(crate) async fn create_document(
    scope: &SystemRunScope,
    name: &str,
    text: &str,
) -> Result<(String, String), Refusal> {
    wire::check_name(name).map_err(|why| Refusal::arg(format!("documents.create: {why}")))?;
    if text.len() > wire::MAX_DOCUMENT_BYTES {
        return Err(Refusal::arg(format!(
            "documents.create: a document holds at most {} bytes",
            wire::MAX_DOCUMENT_BYTES
        )));
    }
    let (attempt, lease) = document_attempt(scope).await?;
    let created: DocumentCreated = call(
        method::DOCUMENT_CREATE,
        json!({ "token": lease.token, "name": name, "text": text }),
    )
    .await?;
    // Created either way: the attempt's end removes it even if this call no longer may use it.
    table()
        .attempts
        .entry((scope.run_id.clone(), attempt))
        .or_default()
        .documents
        .push(Document {
            id: created.id.clone(),
            name: created.name.clone(),
            grant: created.grant,
        });
    scope.still(attempt)?;
    Ok((created.id, created.name))
}

pub(crate) async fn write_document(
    scope: &SystemRunScope,
    id: &str,
    name: &str,
    text: &str,
) -> Result<(), Refusal> {
    if text.len() > wire::MAX_DOCUMENT_BYTES {
        return Err(Refusal::arg(format!(
            "documents.write: a document holds at most {} bytes",
            wire::MAX_DOCUMENT_BYTES
        )));
    }
    let (attempt, lease) = document_attempt(scope).await?;
    own_document(&scope.run_id, attempt, id, name)?;
    link()
        .call(
            method::DOCUMENT_WRITE,
            json!({ "token": lease.token, "id": id, "text": text }),
        )
        .await
        .map_err(|e| refusal(&e))?;
    scope.still(attempt)
}

pub(crate) async fn remove_document(
    scope: &SystemRunScope,
    id: &str,
    name: &str,
) -> Result<(), Refusal> {
    let (attempt, lease) = document_attempt(scope).await?;
    own_document(&scope.run_id, attempt, id, name)?;
    link()
        .call(
            method::DOCUMENT_REMOVE,
            json!({ "token": lease.token, "id": id }),
        )
        .await
        .map_err(|e| refusal(&e))?;
    if let Some(state) = table().attempts.get_mut(&(scope.run_id.clone(), attempt)) {
        state.documents.retain(|doc| doc.id != id);
    }
    scope.still(attempt)
}

// ------------------------------ preparation -----------------------------

/// `systemDialogs("doctor" | "ensure")`. `ensure` holds the operator for the
/// run; the run's dev bookings stand aside from then on.
pub(crate) async fn prepare(scope: &SystemRunScope, verb: &str) -> Result<OperatorDoctor, Refusal> {
    let doctor: OperatorDoctor = match verb {
        "doctor" => call(method::DOCTOR, json!({})).await?,
        "ensure" => {
            call(
                method::ENSURE,
                json!({ "runId": scope.run_id, "timeoutMs": ENSURE_TIMEOUT_MS }),
            )
            .await?
        }
        other => {
            return Err(Refusal::arg(format!(
                "systemDialogs: unknown verb `{other}`"
            )));
        }
    };
    if verb == "ensure" {
        if doctor.state != OperatorState::Ready {
            return Err(Refusal::state(format!(
                "the dialog operator is {:?} after ensure{}",
                doctor.state,
                doctor
                    .detail
                    .as_deref()
                    .map(|d| format!(": {d}"))
                    .unwrap_or_default()
            )));
        }
        if !(scope.live)() {
            return Err(Refusal::state("this automation run has ended"));
        }
        scope.prepared.store(true, Ordering::SeqCst);
        edge::hold_run(&scope.run_id);
    }
    Ok(doctor)
}

// ------------------------------- presenter ------------------------------

/// The platform edge's presenter for shown answers.
pub(crate) struct Presenting;

pub(crate) fn register_presenter() {
    edge::set_presenter(Some(Arc::new(Presenting)));
}

fn wire_shown(spec: &ShownSpec) -> WireShown {
    match spec {
        ShownSpec::Save { name } => WireShown::Save { name: name.clone() },
        ShownSpec::Open { document } => WireShown::Open {
            document: document.id.clone(),
        },
        ShownSpec::Cancel => WireShown::Cancel(true),
    }
}

fn platform_error(refusal: Refusal) -> lingxia_error::Error {
    lingxia_error::Error::new(refusal.code, refusal.message)
}

fn cancelled(why: CancelReason) -> ShownState {
    match why {
        CancelReason::ArmFailed => ShownState::ArmFailed("the dev session could not arm it".into()),
        CancelReason::Revoked => ShownState::Revoked,
        CancelReason::Dropped => {
            ShownState::Incomplete("its call was dropped before it settled".into())
        }
        CancelReason::CompletionLost => {
            ShownState::Incomplete("the dev session did not take its outcome in time".into())
        }
    }
}

fn set_state(entry: u64, state: ShownState) {
    if let Some(shown) = table().shown.get_mut(&entry) {
        shown.state = state;
    }
}

impl Presenter for Presenting {
    fn arm(
        &self,
        entry: u64,
        presentation: Presentation,
    ) -> BoxFuture<'static, Result<Armed, lingxia_error::Error>> {
        drop(lock(&BOOKING));
        Box::pin(async move {
            let armed = self::arm(entry, presentation).await;
            if let Err(error) = &armed {
                set_state(entry, ShownState::ArmFailed(error.message().to_string()));
            }
            armed
        })
    }

    fn authorize(&self, entry: u64) -> bool {
        let Some((run_id, attempt, token)) = table()
            .shown
            .get(&entry)
            .map(|shown| (shown.run_id.clone(), shown.attempt, shown.token.clone()))
        else {
            return false;
        };
        scope_of(&run_id).is_some_and(|scope| scope.holds(attempt, &token))
    }

    fn presented(&self, entry: u64) {
        set_state(entry, ShownState::Presented);
    }

    /// Records why; the drive itself is cancelled by `abandon`, with the gate held.
    fn cancel(&self, entry: u64, _: Option<&Armed>, why: CancelReason) {
        if let Some(shown) = table().shown.get_mut(&entry)
            && !matches!(shown.state, ShownState::ArmFailed(_))
        {
            shown.state = cancelled(why);
        }
    }

    fn abandon(&self, entry: u64, why: CancelReason) -> BoxFuture<'static, ()> {
        Box::pin(abandon(entry, why))
    }

    fn complete(
        &self,
        armed: Armed,
        outcome: DialogOutcome,
    ) -> BoxFuture<'static, Result<(), lingxia_error::Error>> {
        let ended =
            || lingxia_error::Error::invalid_state("the test that booked this answer has ended");
        Box::pin(async move {
            let Some(token) = table().shown.get_mut(&armed.entry).map(|shown| {
                shown.state = ShownState::Completed;
                shown.token.clone()
            }) else {
                return Err(ended());
            };
            let wire_outcome = match &outcome {
                DialogOutcome::Chosen { name, grant } => WireOutcome::Ok {
                    name: name.clone(),
                    grant: grant.clone(),
                },
                DialogOutcome::Dismissed => WireOutcome::Canceled,
                DialogOutcome::Failed { code, message } => WireOutcome::Error {
                    code: code.clone(),
                    message: message.clone(),
                },
            };
            let reported: Result<CompleteResult, Refusal> = call(
                method::COMPLETE,
                json!({ "token": token, "requestId": armed.request_id, "outcome": wire_outcome }),
            )
            .await;
            let mut table = table();
            let Some(shown) = table.shown.get_mut(&armed.entry) else {
                return Err(ended());
            };
            shown.state = match reported {
                Ok(reported) if reported.drive.request_id != armed.request_id => {
                    shown.drive = Some(reported.drive);
                    ShownState::Mismatch("the dev session reported another drive".into())
                }
                Ok(reported) => {
                    let verdict = verify(&shown.spec, &shown.request, &outcome, &reported.drive);
                    shown.drive = Some(reported.drive);
                    match verdict {
                        Ok(()) => ShownState::Verified,
                        Err(why) => ShownState::Mismatch(why),
                    }
                }
                Err(refusal) => ShownState::Incomplete(format!(
                    "its outcome was not taken: {}",
                    refusal.message
                )),
            };
            // Only a verified save of this drive is the test's to delete.
            let saved = match (&shown.state, &shown.spec, &outcome) {
                (
                    ShownState::Verified,
                    ShownSpec::Save { .. },
                    DialogOutcome::Chosen { grant, .. },
                ) if !grant.is_empty() => Some((shown.appid.clone(), grant.clone())),
                _ => None,
            };
            // Affirmative only: a verified outcome of a drive the dev session did not fail.
            let failed = shown
                .drive
                .as_ref()
                .filter(|drive| drive.status == DriveStatus::Failed)
                .map(|drive| {
                    drive.error.as_ref().map_or_else(
                        || format!("the dev session's drive failed at `{}`", drive.step),
                        |error| format!("{}: {}", error.code, error.message),
                    )
                });
            let refusal = failed.or_else(|| match &shown.state {
                ShownState::Verified => None,
                other => Some(state_text(other)),
            });
            let key = (shown.run_id.clone(), shown.attempt);
            if let Some(saved) = saved {
                table.attempts.entry(key).or_default().saved.push(saved);
            }
            match refusal {
                None => Ok(()),
                Some(why) => Err(lingxia_error::Error::invalid_state(format!(
                    "the shown answer was refused, the app did not get its result: {why}"
                ))),
            }
        })
    }
}

async fn arm(entry: u64, presentation: Presentation) -> Result<Armed, lingxia_error::Error> {
    let ended =
        || lingxia_error::Error::invalid_state("the test that booked this answer has ended");
    let (run_id, attempt, token, request_id, params) = {
        let mut table = table();
        let Some(shown) = table.shown.get_mut(&entry) else {
            return Err(ended());
        };
        shown.state = ShownState::Arming;
        shown.request = presentation.request.clone();
        if let (ShownSpec::Save { name: Some(name) }, Some(row)) =
            (&shown.spec, wire::support(platform(), shown.kind))
            && row.shown.contains(&ShownAnswerShape::SaveNamedAsSuggested)
            && presentation
                .request
                .get("suggestedName")
                .and_then(Value::as_str)
                != Some(name)
        {
            return Err(lingxia_error::Error::not_supported(format!(
                "{} saves only under the app's suggested name; {name:?} would need typed text, which goes through the clipboard",
                platform()
            )));
        }
        // Named before it is sent, so a present whose answer never comes can still be cancelled.
        let request_id = format!("{}/{}/{entry}", shown.run_id, shown.attempt);
        shown.request_id = Some(request_id.clone());
        let params = json!({
            "token": shown.token,
            "requestId": request_id,
            "appid": presentation.appid,
            "kind": presentation.kind,
            "answer": wire_shown(&shown.spec),
            "request": presentation.request,
        });
        (
            shown.run_id.clone(),
            shown.attempt,
            shown.token.clone(),
            request_id,
            params,
        )
    };
    let armed: PresentResult = call(method::PRESENT, params)
        .await
        .map_err(platform_error)?;
    if armed.request_id != request_id {
        return Err(lingxia_error::Error::invalid_state(
            "the dev session armed a drive this answer did not ask for",
        ));
    }
    let current = scope_of(&run_id).is_some_and(|scope| scope.holds(attempt, &token));
    if !armed.armed || !current {
        return Err(ended());
    }
    Ok(Armed { entry, request_id })
}

/// Cancel the drive a failed arm may have started; if the dev session cannot say it is gone,
/// the attempt's token goes, and with it every drive armed under it.
async fn abandon(entry: u64, why: CancelReason) {
    let Some((run_id, attempt, token, request_id)) = table().shown.get(&entry).and_then(|shown| {
        Some((
            shown.run_id.clone(),
            shown.attempt,
            shown.token.clone(),
            shown.request_id.clone()?,
        ))
    }) else {
        return;
    };
    let cancel = link().call(
        method::CANCEL,
        json!({ "token": token, "requestId": request_id, "reason": why.as_str() }),
    );
    // `canceling` means the drive is still running: not settled.
    if let Ok(Ok(reply)) = tokio::time::timeout(CLEANUP_CALL, cancel).await
        && matches!(
            reply.get("state").and_then(Value::as_str),
            Some("canceled" | "performed" | "failed")
        )
    {
        return;
    }
    if let Some(scope) = scope_of(&run_id) {
        let mut lease = lock(&scope.lease);
        if lease
            .as_ref()
            .is_some_and(|lease| lease.attempt == attempt && lease.token == token)
        {
            *lease = None;
        }
    }
    link().notify(method::RELEASE, json!({ "token": token }));
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            let hex = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
            out.push(hex(bytes[i + 1]) * 16 + hex(bytes[i + 2]));
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The outcome is the one the answer asked for.
fn verify(
    spec: &ShownSpec,
    request: &Value,
    outcome: &DialogOutcome,
    drive: &DriveReport,
) -> Result<(), String> {
    if drive.status != DriveStatus::Performed {
        let error = drive
            .error
            .as_ref()
            .map(|error| format!(": {}", error.message))
            .unwrap_or_default();
        return Err(format!(
            "the operator's drive was {:?} at `{}`{error}",
            drive.status, drive.step
        ));
    }
    match (spec, outcome) {
        (ShownSpec::Cancel, DialogOutcome::Dismissed) => Ok(()),
        (ShownSpec::Save { name }, DialogOutcome::Chosen { name: saved, .. }) => {
            let expected = name
                .clone()
                .or_else(|| {
                    request
                        .get("suggestedName")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_default();
            if *saved == expected {
                Ok(())
            } else {
                Err(format!(
                    "the save chose {saved:?}, the answer named {expected:?}"
                ))
            }
        }
        (ShownSpec::Open { document }, DialogOutcome::Chosen { name, grant }) => {
            if *name != document.name {
                Err(format!(
                    "the pick chose {name:?}, the answer named {:?}",
                    document.name
                ))
            } else if document.grant.is_empty()
                || percent_decode(grant) != percent_decode(&document.grant)
            {
                Err(format!(
                    "the pick returned a grant that is not document {:?}",
                    document.name
                ))
            } else {
                Ok(())
            }
        }
        (_, outcome) => Err(format!("the call ended {}", describe(outcome))),
    }
}

fn describe(outcome: &DialogOutcome) -> String {
    match outcome {
        DialogOutcome::Chosen { name, .. } => format!("with {name:?} chosen"),
        DialogOutcome::Dismissed => "canceled".into(),
        DialogOutcome::Failed { code, message } => format!("with {code}: {message}"),
    }
}

// ------------------------------- finalizer ------------------------------

/// What the attempt's finalizer found. The first four fail the spec; `cleanup`
/// stops the run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct AnswersEnd {
    pub unused: Vec<String>,
    pub incomplete: Vec<String>,
    pub mismatched: Vec<String>,
    /// Misuse of the platform edge (a booked answer never read, a dialog presented outside a scope).
    pub errors: Vec<String>,
    pub cleanup: Vec<String>,
    /// A dialog of the app was still up at the test's end.
    pub dismissed: bool,
}

async fn bounded<T>(
    what: &str,
    fut: impl std::future::Future<Output = Result<T, Refusal>>,
) -> Result<T, String> {
    match tokio::time::timeout(CLEANUP_CALL, fut).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(refusal)) => Err(format!("{what}: {}", refusal.message)),
        Err(_) => Err(format!(
            "{what} did not finish within {} s",
            CLEANUP_CALL.as_secs()
        )),
    }
}

/// End attempt `attempt` of `run_id`: classify, cancel, settle, report, then
/// remove what it created. Runs once; a second call finds nothing.
pub(crate) async fn finalize(run_id: &str, attempt: u64) -> AnswersEnd {
    let scope = scope_of(run_id);
    let _once = match &scope {
        Some(scope) => {
            let mut done = scope.finalizing.lock().await;
            if !done.insert(attempt) {
                return AnswersEnd::default();
            }
            Some(done)
        }
        None => None,
    };
    let mut end = AnswersEnd::default();

    // 1. Classify, after revoking what is still arming.
    // Closed with the reclaim: a booking still on its way is refused, not left for later. Under
    // BOOKING, so a shown answer is queued and in the table together, or not at all.
    let reclaimed = {
        let _booking = lock(&BOOKING);
        edge::close_attempt(run_id, attempt)
    };
    end.errors = reclaimed.errors;
    let (state, mut answers) = {
        let mut table = table();
        let state = table
            .attempts
            .remove(&(run_id.to_string(), attempt))
            .unwrap_or_default();
        let answers: Vec<ShownAnswer> = state
            .shown
            .iter()
            .filter_map(|id| table.shown.remove(id))
            .collect();
        (state, answers)
    };
    for (_, kind, shown) in &reclaimed.unused {
        if !shown {
            end.unused
                .push(format!("a booked `{kind}` answer was never used"));
        }
    }
    let mut open = Vec::new();
    for answer in &answers {
        let what = format!("the shown `{}` answer", answer.kind);
        match &answer.state {
            ShownState::Booked => end.unused.push(format!(
                "{what} was never used: the app presented no `{}` dialog",
                answer.kind
            )),
            ShownState::Arming | ShownState::Revoked => {
                end.incomplete
                    .push(format!("{what} was still arming when the test ended"));
                open.push(answer.request_id.clone());
            }
            ShownState::ArmFailed(why) => {
                end.incomplete.push(format!("{what} was not armed: {why}"))
            }
            ShownState::Presented | ShownState::Completed => {
                end.incomplete
                    .push(format!("{what}'s dialog was up but its call never settled"));
                open.push(answer.request_id.clone());
            }
            ShownState::Incomplete(why) => end.incomplete.push(format!("{what}: {why}")),
            ShownState::Mismatch(why) => end.mismatched.push(format!("{what}: {why}")),
            ShownState::Verified => {}
        }
    }

    let lease = scope
        .as_ref()
        .and_then(|scope| lock(&scope.lease).clone())
        .filter(|lease| lease.attempt == attempt);
    if let Some(lease) = &lease {
        // 2. Cancel what is open.
        for request_id in open.iter().flatten() {
            {
                let cancel = link().call(
                    method::CANCEL,
                    json!({ "token": lease.token, "requestId": request_id, "reason": "attemptEnded" }),
                );
                if let Err(why) = bounded("cancelling a drive", async {
                    cancel.await.map_err(|e| refusal(&e))
                })
                .await
                {
                    end.cleanup.push(why);
                }
            }
        }
        // 3. Settle: every drive done, any dialog left dismissed.
        match bounded(
            "settling the attempt's dialogs",
            call::<SettleResult>(method::SETTLE, json!({ "token": lease.token })),
        )
        .await
        {
            Ok(settled) => {
                if settled.dismissed {
                    end.dismissed = true;
                    end.incomplete.push(
                        "a system dialog was still up at the test's end; the operator dismissed it"
                            .into(),
                    );
                }
                end.cleanup.extend(settled.failures);
                for drive in settled.drives {
                    if let Some(answer) = answers.iter_mut().find(|answer| {
                        answer.request_id.as_deref() == Some(drive.request_id.as_str())
                    }) {
                        answer.drive = Some(drive);
                    }
                }
            }
            Err(why) => end.cleanup.push(why),
        }
    }

    // 4. One diagnostic per shown answer.
    if let Some(scope) = &scope {
        for answer in &answers {
            (scope.emit)(json!({
                "type": "diagnostic",
                "phase": "system_dialog",
                "message": format!("shown `{}` answer: {}", answer.kind, state_text(&answer.state)),
                "data": { "kind": answer.kind, "requestId": answer.request_id, "drive": answer.drive },
            }));
        }
    }

    // 5. Remove what the attempt made.
    for (appid, grant) in &state.saved {
        let Some(reclaimer) = edge::document_reclaimer() else {
            end.cleanup
                .push("a saved document could not be removed: this host has no reclaimer".into());
            continue;
        };
        let deleted = reclaimer.delete_and_forget(appid, grant);
        if let Err(why) = bounded("removing a saved document", async {
            deleted
                .await
                .map_err(|e| Refusal::state(e.message().to_string()))
        })
        .await
        {
            end.cleanup.push(why);
        }
    }
    if let Some(lease) = &lease {
        for document in &state.documents {
            let removed = link().call(
                method::DOCUMENT_REMOVE,
                json!({ "token": lease.token, "id": document.id }),
            );
            if let Err(why) = bounded(&format!("removing document {:?}", document.name), async {
                removed.await.map_err(|e| refusal(&e))
            })
            .await
            {
                end.cleanup.push(why);
            }
        }
        link().notify(method::RELEASE, json!({ "token": lease.token }));
    }
    end.cleanup
        .extend(edge::forget(|owner| owner.of_attempt(run_id, attempt)));
    if let Some(scope) = &scope {
        let mut held = lock(&scope.lease);
        if held.as_ref().is_some_and(|held| held.attempt == attempt) {
            *held = None;
        }
    }
    end
}

fn state_text(state: &ShownState) -> String {
    match state {
        ShownState::Booked => "never used".into(),
        ShownState::Arming => "still arming".into(),
        ShownState::ArmFailed(why) => format!("not armed: {why}"),
        ShownState::Revoked => "revoked while arming".into(),
        ShownState::Incomplete(why) => format!("incomplete: {why}"),
        ShownState::Presented => "presented, never settled".into(),
        ShownState::Completed => "settled, not verified".into(),
        ShownState::Verified => "verified".into(),
        ShownState::Mismatch(why) => format!("mismatch: {why}"),
    }
}

/// The run ended: its answers, documents' bookkeeping and token go.
pub(crate) fn clear_run(run_id: &str) {
    edge::end_run(run_id);
    let scope = lock(&RUNS).remove(run_id).and_then(|weak| weak.upgrade());
    {
        let mut table = table();
        table.shown.retain(|_, shown| shown.run_id != run_id);
        table.attempts.retain(|(run, _), _| run != run_id);
    }
    if let Some(lease) = scope.and_then(|scope| lock(&scope.lease).take()) {
        link().notify(method::RELEASE, json!({ "token": lease.token }));
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
