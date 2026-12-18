//! Shown answers, the dev session's side: tokens per spec attempt, the drives
//! that answer the app's dialog on screen, and fixture documents.
//!
//! A token belongs to the runtime connection that claimed it and to its run's
//! hold on the operator; every call rechecks both. A drive runs on its own
//! thread, one device act at a time through [`DialogOperator::run_act`], so
//! ownership is revalidated by the device before each act. Saves are found
//! again from a baseline taken at arm time: one whose outcome never arrives,
//! or arrives after its attempt ended, is removed here and reported, never
//! left behind silently.

use super::drive::{self, Ops, Primitives};
use super::{Baseline, DialogOperator, Documents, OperatorError, Placed};
use lingxia_control_protocol::methods::session::operator::code;
use lingxia_control_protocol::presentation::{
    CancelParams, ClaimParams, ClaimResult, CompleteParams, CompleteResult, DocumentCreateParams,
    DocumentCreated, DocumentRemoveParams, DocumentWriteParams, DriveError, DriveReport,
    DriveStatus, MAX_DOCUMENT_BYTES, OperatorPresentation, PresentParams, PresentResult,
    ReleaseResult, SettleResult, ShownAnswerShape, TokenParams, WireError, WireOutcome, WireShown,
    check_name, support, supports_documents,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The app's dialog appears this long after `present` at most.
const APPEAR_WITHIN: Duration = Duration::from_secs(10);
/// One device act, a restart of a dead backend included.
const ACT_WITHIN: Duration = Duration::from_secs(8);
/// A route step waits this long for its node after the tap before it.
const STEP_WITHIN: Duration = Duration::from_secs(8);
/// `complete` waits this long for its drive; the runtime gives the call 5 s.
const COMPLETE_WAIT: Duration = Duration::from_secs(4);
/// `settle`, `cancel` and `release` wait this long for running drives; the
/// runtime bounds each cleanup call at 4 s.
const DRAIN_WAIT: Duration = Duration::from_millis(2500);
/// `complete`'s drive error when the app's outcome is not what the operator
/// did: the runtime then withholds the outcome from the app and drops its grant.
pub(crate) const OUTCOME_MISMATCH: &str = "outcome_mismatch";
/// `cancel`'s state when the drive did not stop within the wait: not settled, so the runtime
/// releases the attempt token.
pub(crate) const UNSETTLED: &str = "canceling";
/// Ended tokens kept so a late `complete` is still recognised.
const TOMBSTONES: usize = 64;

fn wire(error: OperatorError) -> WireError {
    WireError {
        code: error.code,
        message: error.message,
    }
}

/// Every screen of a drive is the dialog it started on: a backend that names its dialog
/// (`record`) must name the same one.
fn same_picker(pinned: &Option<Value>, now: &Value) -> Result<(), OperatorError> {
    let Some(pinned) = pinned else {
        return Ok(());
    };
    match now.pointer("/dialog/record") {
        Some(record) if record == pinned => Ok(()),
        _ => Err(OperatorError::new(
            "failed",
            "another picker than the one the drive started on is up",
        )),
    }
}

/// The save button to press again on `fresh`, after a press on `before` came too late:
/// the name field still reads `saved` and the button is the same control.
fn recheck_save(
    before: &Value,
    pressed: &str,
    fresh: &Value,
    saved: &str,
    save_button: impl Fn(&Value) -> Option<String>,
) -> Result<String, OperatorError> {
    let named = find(&fresh["nodes"], &|node| {
        field(node, "role") == Some("textField")
    })
    .and_then(|node| field(node, "text"));
    if named != Some(saved) {
        return Err(OperatorError::new(
            "failed",
            format!("the name field reads {named:?} after a redraw, not {saved:?}"),
        ));
    }
    let again = save_button(fresh)
        .ok_or_else(|| OperatorError::new("failed", "the save button is gone after a redraw"))?;
    same_control(before, pressed, fresh, &again)?;
    Ok(again)
}

/// `again` on `fresh` is the control `was` named on `before`: refs are per snapshot, so a
/// redrawn control is known by its role, id, label and text.
fn same_control(
    before: &Value,
    was: &str,
    fresh: &Value,
    again: &str,
) -> Result<(), OperatorError> {
    fn control<'a>(snapshot: &'a Value, at: &str) -> Option<[Option<&'a str>; 4]> {
        find(&snapshot["nodes"], &|node| reference(node) == at)
            .map(|node| ["role", "id", "label", "text"].map(|name| field(node, name)))
    }
    match (control(before, was), control(fresh, again)) {
        (Some(was), Some(now)) if was == now => Ok(()),
        _ => Err(OperatorError::new(
            "failed",
            "the control to press is another one after a redraw",
        )),
    }
}

fn refuse(code: &str, message: impl Into<String>) -> WireError {
    WireError {
        code: code.to_string(),
        message: message.into(),
    }
}

#[derive(Debug, Clone)]
struct Drive {
    request_id: String,
    kind: String,
    answer: WireShown,
    request: Value,
    /// The documents before the dialog: a save is a row not among them.
    baseline: Option<Baseline>,
    /// `None` while driving.
    status: Option<DriveStatus>,
    step: String,
    error: Option<DriveError>,
    started: Instant,
    elapsed: Duration,
    canceled: Arc<AtomicBool>,
    /// The save button was pressed: a document may exist from here on.
    pressed: bool,
    /// The press took and the picker closed, under this name.
    confirmed: Option<String>,
    /// The one new document of the confirmed name, seen right after the picker closed: the
    /// only row the session may remove for this save.
    made: Option<u64>,
    /// `complete` took the app's outcome.
    completed: bool,
    /// The saved document was removed (or could not be) by this session.
    accounted: bool,
}

impl Drive {
    fn report(&self) -> DriveReport {
        DriveReport {
            request_id: self.request_id.clone(),
            status: self.status.unwrap_or(DriveStatus::Failed),
            step: self.step.clone(),
            error: self.error.clone().or_else(|| {
                self.status.is_none().then(|| DriveError {
                    code: "timeout".into(),
                    message: format!("still at `{}`", self.step),
                })
            }),
            elapsed_ms: if self.status.is_some() {
                self.elapsed.as_millis() as u64
            } else {
                self.started.elapsed().as_millis() as u64
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Released,
    Superseded,
    RunEnded,
}

#[derive(Debug)]
struct Document {
    row: u64,
    name: String,
}

#[derive(Debug)]
struct Token {
    run_id: String,
    attempt: u64,
    epoch: u64,
    runtime: u64,
    drives: Vec<Drive>,
    documents: HashMap<String, Document>,
    /// Verified saves the app cannot delete itself; settle removes them.
    saves: Vec<Document>,
    /// Canceled before their `present` arrived: that present is refused.
    canceled_early: HashSet<String>,
    ended: Option<Ended>,
    ended_order: u64,
    /// When it was minted: a later token of the run is its successor.
    minted: u64,
}

#[derive(Default)]
struct Book {
    tokens: HashMap<String, Token>,
    next: u64,
}

pub(crate) struct Presentations {
    this: std::sync::Weak<Presentations>,
    operator: Arc<DialogOperator>,
    book: Mutex<Book>,
    changed: Condvar,
}

/// What a drive step reports when it stops early.
struct Stop {
    step: &'static str,
    status: DriveStatus,
    error: Option<OperatorError>,
}

fn failed(step: &'static str, error: OperatorError) -> Stop {
    Stop {
        step,
        status: DriveStatus::Failed,
        error: Some(error),
    }
}

/// The dialog class a kind's picker shows as.
fn class_of(kind: &str) -> Option<&'static str> {
    match kind {
        "pick.saveFile" => Some("savePicker"),
        "pick.file.readwrite" => Some("openPicker"),
        _ => None,
    }
}

/// Every node, depth first, that `wanted` accepts.
pub(crate) fn find_all<'a>(nodes: &'a Value, wanted: &dyn Fn(&Value) -> bool) -> Vec<&'a Value> {
    let mut out = Vec::new();
    for node in nodes.as_array().into_iter().flatten() {
        if wanted(node) {
            out.push(node);
        }
        if let Some(children) = node.get("children") {
            out.extend(find_all(children, wanted));
        }
    }
    out
}

/// The first node, depth first, that `wanted` accepts.
pub(crate) fn find<'a>(nodes: &'a Value, wanted: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    for node in nodes.as_array()? {
        if wanted(node) {
            return Some(node);
        }
        if let Some(found) = node
            .get("children")
            .and_then(|children| find(children, wanted))
        {
            return Some(found);
        }
    }
    None
}

fn field<'a>(node: &'a Value, name: &str) -> Option<&'a str> {
    node.get(name).and_then(Value::as_str)
}

pub(crate) fn reference(node: &Value) -> String {
    field(node, "ref").unwrap_or_default().to_string()
}

impl Presentations {
    pub(crate) fn new(operator: Arc<DialogOperator>) -> Arc<Self> {
        Arc::new_cyclic(|this| Self {
            this: this.clone(),
            operator,
            book: Mutex::new(Book::default()),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Book> {
        self.book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn documents(&self) -> Result<&dyn Documents, WireError> {
        self.operator.documents().ok_or_else(|| {
            refuse(
                "unsupported",
                format!("{} has no fixture documents", self.operator.platform_id()),
            )
        })
    }

    /// The token, if `runtime` may still use it.
    fn live<'a>(
        &self,
        book: &'a mut Book,
        runtime: u64,
        token: &str,
    ) -> Result<&'a mut Token, WireError> {
        let held = book.tokens.get_mut(token).ok_or_else(|| {
            refuse(
                code::TOKEN_STALE,
                "this dev session did not mint that token",
            )
        })?;
        if held.runtime != runtime {
            return Err(refuse(
                code::TOKEN_STALE,
                "the token was claimed on another connection of the app",
            ));
        }
        match held.ended {
            Some(Ended::Superseded) => {
                return Err(refuse(
                    code::TOKEN_SUPERSEDED,
                    "a newer claim of this run replaced the token",
                ));
            }
            Some(_) => return Err(refuse(code::TOKEN_STALE, "the token was released")),
            None => {}
        }
        if !self.operator.run_holds_for(&held.run_id, runtime) {
            return Err(refuse(
                code::TOKEN_STALE,
                format!("run {} no longer holds the dialog operator", held.run_id),
            ));
        }
        Ok(held)
    }

    fn end(&self, book: &mut Book, token: &str, why: Ended) -> Vec<Document> {
        book.next += 1;
        let order = book.next;
        let Some(held) = book.tokens.get_mut(token) else {
            return Vec::new();
        };
        if held.ended.is_some() {
            return Vec::new();
        }
        held.ended = Some(why);
        held.ended_order = order;
        for drive in &held.drives {
            drive.canceled.store(true, Ordering::SeqCst);
        }
        let documents = held
            .documents
            .drain()
            .map(|(_, doc)| doc)
            .chain(held.saves.drain(..))
            .collect();
        // Keep a bounded number of ended tokens for late completes.
        let mut ended: Vec<(u64, String)> = book
            .tokens
            .iter()
            .filter(|(_, token)| token.ended.is_some())
            .map(|(id, token)| (token.ended_order, id.clone()))
            .collect();
        if ended.len() > TOMBSTONES {
            ended.sort();
            for (_, id) in &ended[..ended.len() - TOMBSTONES] {
                book.tokens.remove(id);
            }
        }
        self.changed.notify_all();
        documents
    }

    /// Fixtures of an ended token, removed off the caller's thread.
    fn remove_later(&self, documents: Vec<Document>) {
        let Some(this) = self.this.upgrade().filter(|_| !documents.is_empty()) else {
            return;
        };
        std::thread::spawn(move || {
            let Some(store) = this.operator.documents() else {
                return;
            };
            for doc in documents {
                if let Err(error) = store.remove(doc.row) {
                    eprintln!(
                        "[lingxia dev] fixture document {:?} was not removed: {}",
                        doc.name, error.message
                    );
                }
            }
        });
    }

    /// The run ended: its tokens end, its drives stop, its fixtures go.
    pub(crate) fn end_run(&self, run_id: &str) {
        let documents = {
            let mut book = self.lock();
            let ids: Vec<String> = book
                .tokens
                .iter()
                .filter(|(_, token)| token.run_id == run_id && token.ended.is_none())
                .map(|(id, _)| id.clone())
                .collect();
            ids.iter()
                .flat_map(|id| self.end(&mut book, id, Ended::RunEnded))
                .collect()
        };
        self.remove_later(documents);
    }

    /// The connection went away or was replaced: its tokens end.
    pub(crate) fn end_runtime(&self, runtime: u64) {
        let documents = {
            let mut book = self.lock();
            let ids: Vec<String> = book
                .tokens
                .iter()
                .filter(|(_, token)| token.runtime == runtime && token.ended.is_none())
                .map(|(id, _)| id.clone())
                .collect();
            ids.iter()
                .flat_map(|id| self.end(&mut book, id, Ended::RunEnded))
                .collect()
        };
        self.remove_later(documents);
    }

    fn drive_mut<'a>(book: &'a mut Book, token: &str, request_id: &str) -> Option<&'a mut Drive> {
        book.tokens
            .get_mut(token)?
            .drives
            .iter_mut()
            .find(|drive| drive.request_id == request_id)
    }

    fn flag(&self, token: &str, request_id: &str) -> Option<Arc<AtomicBool>> {
        Self::drive_mut(&mut self.lock(), token, request_id)
            .map(|drive| Arc::clone(&drive.canceled))
    }

    fn set_step(&self, token: &str, request_id: &str, step: &str) {
        if let Some(drive) = Self::drive_mut(&mut self.lock(), token, request_id) {
            drive.step = step.to_string();
        }
    }

    /// Wait until `done` holds for the book or `within` passes.
    fn wait(&self, within: Duration, done: impl Fn(&Book) -> bool) -> MutexGuard<'_, Book> {
        let until = Instant::now() + within;
        let mut book = self.lock();
        while !done(&book) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            book = self
                .changed
                .wait_timeout(book, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        book
    }

    fn running(book: &Book, token: &str) -> bool {
        book.tokens
            .get(token)
            .is_some_and(|held| held.drives.iter().any(|drive| drive.status.is_none()))
    }

    fn act<T>(
        &self,
        run_id: &str,
        runtime: u64,
        act: impl FnOnce(&mut Ops<'_>) -> Result<T, OperatorError>,
    ) -> Result<T, OperatorError> {
        self.operator
            .run_act(run_id, runtime, ACT_WITHIN, |connection| {
                act(&mut Ops(connection))
            })
    }

    /// [`Self::act`] for a drive: once it is canceled no further act reaches
    /// the phone, since the check runs under the operator's act lock.
    fn act_for<T>(
        &self,
        canceled: &AtomicBool,
        run_id: &str,
        runtime: u64,
        act: impl FnOnce(&mut Ops<'_>) -> Result<T, OperatorError>,
    ) -> Result<T, OperatorError> {
        self.act(run_id, runtime, |ops| {
            if canceled.load(Ordering::SeqCst) {
                return Err(OperatorError::new("canceled", "the drive was canceled"));
            }
            act(ops)
        })
    }

    /// Back out of whatever dialog of the app is up: `Ok(true)` when one was.
    /// Back out of a dialog of the app for `token`'s cleanup. The check runs
    /// under the operator's act lock: once a later token of the run exists, or
    /// any other token has a drive, the dialog on screen may be theirs.
    fn dismiss_for(&self, token: &str, run_id: &str, runtime: u64) -> Result<bool, OperatorError> {
        self.act(run_id, runtime, |ops| {
            {
                let book = self.lock();
                let minted = book.tokens.get(token).map_or(u64::MAX, |held| held.minted);
                let succeeded = book.tokens.iter().any(|(id, other)| {
                    id != token
                        && ((other.run_id == run_id && other.minted > minted)
                            || other.drives.iter().any(|drive| drive.status.is_none()))
                });
                if succeeded {
                    return Ok(false);
                }
            }
            drive::dismiss(ops)
        })
    }

    // ------------------------------- the drive ------------------------------

    fn spawn_drive(&self, token: String, request_id: String, run_id: String, runtime: u64) {
        let Some(this) = self.this.upgrade() else {
            return;
        };
        std::thread::spawn(move || {
            let outcome = this.perform(&token, &request_id, &run_id, runtime);
            let stop = match outcome {
                Ok(()) => None,
                Err(stop) => Some(stop),
            };
            // A failed drive leaves no dialog of the app up; a canceled one
            // acts no more, and settle or release clean up after it.
            if stop
                .as_ref()
                .is_some_and(|stop| stop.status == DriveStatus::Failed)
                && let Some(canceled) = this.flag(&token, &request_id)
            {
                let _ = this.act_for(&canceled, &run_id, runtime, |ops| drive::dismiss(ops));
            }
            let mut book = this.lock();
            if let Some(drive) = Self::drive_mut(&mut book, &token, &request_id) {
                drive.elapsed = drive.started.elapsed();
                match stop {
                    None => drive.status = Some(DriveStatus::Performed),
                    Some(stop) => {
                        drive.status = Some(stop.status);
                        drive.step = stop.step.to_string();
                        drive.error = stop.error.map(|error| DriveError {
                            code: error.code,
                            message: error.message,
                        });
                    }
                }
            }
            this.changed.notify_all();
        });
    }

    fn perform(
        &self,
        token: &str,
        request_id: &str,
        run_id: &str,
        runtime: u64,
    ) -> Result<(), Stop> {
        let (kind, answer, request, canceled) = {
            let mut book = self.lock();
            let Some(drive) = Self::drive_mut(&mut book, token, request_id) else {
                return Err(failed(
                    "await",
                    OperatorError::new("failed", "the drive is gone"),
                ));
            };
            (
                drive.kind.clone(),
                drive.answer.clone(),
                drive.request.clone(),
                Arc::clone(&drive.canceled),
            )
        };
        // An act the cancel refused ends the drive as canceled, not failed.
        let failed = |step: &'static str, error: OperatorError| {
            if error.code == "canceled" {
                Stop {
                    step,
                    status: DriveStatus::Canceled,
                    error: None,
                }
            } else {
                failed(step, error)
            }
        };
        let check = |step: &'static str| -> Result<(), Stop> {
            if canceled.load(Ordering::SeqCst) {
                Err(Stop {
                    step,
                    status: DriveStatus::Canceled,
                    error: None,
                })
            } else {
                Ok(())
            }
        };
        let expected = class_of(&kind).expect("checked at present");

        // await: the app's dialog of this kind, and nothing else.
        let until = Instant::now() + APPEAR_WITHIN;
        let mut snapshot = loop {
            check("await")?;
            match self.act_for(&canceled, run_id, runtime, |ops| ops.snapshot()) {
                Ok(snapshot) => {
                    let class = snapshot
                        .pointer("/dialog/class")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if class == expected {
                        break snapshot;
                    }
                    return Err(failed(
                        "await",
                        OperatorError::new(
                            "failed",
                            format!(
                                "a {class} dialog came up, not the {expected} the answer is for"
                            ),
                        ),
                    ));
                }
                Err(error) if error.code == "not_found" || error.code == code::DIALOG_NOT_OWNED => {
                    if Instant::now() >= until {
                        return Err(failed(
                            "await",
                            OperatorError::new(
                                "timeout",
                                format!(
                                    "no {expected} of the app came up within {} s ({})",
                                    APPEAR_WITHIN.as_secs(),
                                    error.message
                                ),
                            ),
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(150));
                }
                Err(error) => return Err(failed("await", error)),
            }
        };

        // Every later act is on the picker the app brought up.
        let pinned = snapshot.pointer("/dialog/record").cloned();
        match answer {
            WireShown::Cancel(_) => {
                self.set_step(token, request_id, "dismiss");
                check("dismiss")?;
                self.act_for(&canceled, run_id, runtime, |ops| drive::dismiss(ops))
                    .map_err(|error| failed("dismiss", error))?;
                Ok(())
            }
            WireShown::Save { name } => {
                let suggested = field(&request, "suggestedName").map(str::to_string);
                let text = |snapshot: &Value| {
                    find(&snapshot["nodes"], &|node| {
                        field(node, "role") == Some("textField")
                    })
                    .map(|node| {
                        (
                            reference(node),
                            field(node, "text").unwrap_or_default().to_string(),
                        )
                    })
                };
                let (field_ref, shown) = text(&snapshot).ok_or_else(|| {
                    failed(
                        "name",
                        OperatorError::new("failed", "the save picker has no name field"),
                    )
                })?;
                let saved = match name {
                    // Nothing to type: HarmonyOS can save only this way.
                    Some(name) if name == shown => shown,
                    Some(name) => {
                        self.set_step(token, request_id, "name");
                        check("name")?;
                        let dialog = snapshot["dialog"].clone();
                        self.act_for(&canceled, run_id, runtime, |ops| {
                            ops.set_text(&dialog, &field_ref, &name)
                        })
                        .map_err(|error| failed("name", error))?;
                        snapshot = self
                            .act_for(&canceled, run_id, runtime, |ops| ops.snapshot())
                            .map_err(|error| failed("name", error))?;
                        same_picker(&pinned, &snapshot).map_err(|error| failed("name", error))?;
                        match text(&snapshot) {
                            Some((_, now)) if now == name => name,
                            other => {
                                return Err(failed(
                                    "name",
                                    OperatorError::new(
                                        "failed",
                                        format!(
                                            "the name field reads {:?} after typing {name:?}",
                                            other.map(|(_, now)| now).unwrap_or_default()
                                        ),
                                    ),
                                ));
                            }
                        }
                    }
                    None => {
                        if let Some(suggested) = &suggested
                            && *suggested != shown
                        {
                            return Err(failed(
                                "name",
                                OperatorError::new(
                                    "failed",
                                    format!(
                                        "the name field reads {shown:?}, not the suggested {suggested:?}"
                                    ),
                                ),
                            ));
                        }
                        shown
                    }
                };
                self.set_step(token, request_id, "confirm");
                let confirm = self
                    .operator
                    .pickers()
                    .and_then(|pickers| pickers.save_button(&snapshot))
                    .ok_or_else(|| {
                        failed(
                            "confirm",
                            OperatorError::new("failed", "the save picker has no save button"),
                        )
                    })?;
                check("confirm")?;
                let dialog = snapshot["dialog"].clone();
                let mark = |confirmed: Option<String>| {
                    let mut book = self.lock();
                    if let Some(drive) = Self::drive_mut(&mut book, token, request_id) {
                        drive.pressed = true;
                        drive.confirmed = confirmed;
                    }
                };
                // From the press on a document may exist, whatever the act answers.
                let mut after = self.act_for(&canceled, run_id, runtime, |ops| {
                    mark(None);
                    ops.click(&dialog, &confirm)
                });
                // A picker still redrawing outdates the snapshot: one retry on a fresh one of
                // the same picker, still naming `saved`, with the same save button.
                if matches!(&after, Err(error) if error.code == "stale") {
                    let fresh = self
                        .act_for(&canceled, run_id, runtime, |ops| ops.snapshot())
                        .map_err(|error| failed("confirm", error))?;
                    same_picker(&pinned, &fresh).map_err(|error| failed("confirm", error))?;
                    let again = recheck_save(&snapshot, &confirm, &fresh, &saved, |snapshot| {
                        self.operator
                            .pickers()
                            .and_then(|pickers| pickers.save_button(snapshot))
                    })
                    .map_err(|error| failed("confirm", error))?;
                    check("confirm")?;
                    let dialog = fresh["dialog"].clone();
                    after = self.act_for(&canceled, run_id, runtime, |ops| {
                        mark(None);
                        ops.click(&dialog, &again)
                    });
                }
                let after = after.map_err(|error| failed("confirm", error))?;
                if !after.get("dialog").is_none_or(Value::is_null) {
                    return Err(failed(
                        "confirm",
                        OperatorError::new(
                            "failed",
                            "the save picker stayed up after its save button",
                        ),
                    ));
                }
                let made = self.made_by_save(token, request_id, &saved);
                mark(Some(saved));
                if let Some(made) = made {
                    let mut book = self.lock();
                    if let Some(drive) = Self::drive_mut(&mut book, token, request_id) {
                        drive.made = Some(made);
                    }
                }
                Ok(())
            }
            WireShown::Open { document } => {
                let (name, row) = {
                    let book = self.lock();
                    book.tokens
                        .get(token)
                        .and_then(|held| held.documents.get(&document))
                        .map(|doc| (doc.name.clone(), doc.row))
                }
                .ok_or_else(|| {
                    failed(
                        "choose",
                        OperatorError::new("stale", "the fixture document was removed"),
                    )
                })?;
                let pickers = self.operator.pickers().ok_or_else(|| {
                    failed("navigate", OperatorError::new("unsupported", "no pickers"))
                })?;
                let routes = pickers.open_route(&name);
                let mut at = 0;
                while at < routes.len() {
                    self.set_step(token, request_id, routes[at].step);
                    let until = Instant::now() + STEP_WITHIN;
                    let target = loop {
                        check(routes[at].step)?;
                        same_picker(&pinned, &snapshot)
                            .map_err(|error| failed(routes[at].step, error))?;
                        // The picker reopens where it was last left: navigation is skipped only
                        // to a step whose starting screen the backend proves is on screen.
                        let navigations = routes[at..]
                            .iter()
                            .take_while(|route| route.step == "navigate")
                            .count();
                        let ahead = (at + 1..=at + navigations)
                            .rev()
                            .filter(|later| *later < routes.len())
                            .filter(|later| pickers.proves_start(&name, *later, &snapshot))
                            .find_map(|later| {
                                (routes[later].locate)(&snapshot)
                                    .ok()
                                    .map(|target| (later, target))
                            });
                        if let Some((later, target)) = ahead {
                            at = later;
                            self.set_step(token, request_id, routes[at].step);
                            break target;
                        }
                        match (routes[at].locate)(&snapshot) {
                            Ok(target) => break target,
                            Err(miss) if miss.retry && Instant::now() < until => {
                                std::thread::sleep(Duration::from_millis(150));
                                snapshot = self
                                    .act_for(&canceled, run_id, runtime, |ops| ops.snapshot())
                                    .map_err(|error| failed(routes[at].step, error))?;
                            }
                            Err(miss) => return Err(failed(routes[at].step, miss.error)),
                        }
                    };
                    let route = &routes[at];
                    let step = route.step;
                    // Before every choosing tap, the confirm included: the fixture is still the
                    // one document of its name.
                    if step == "choose" {
                        self.prove_only(&name, row)
                            .map_err(|error| failed(step, error))?;
                    }
                    check(step)?;
                    let dialog = snapshot["dialog"].clone();
                    let mut after = self.act_for(&canceled, run_id, runtime, |ops| {
                        ops.click(&dialog, &target)
                    });
                    // As for the save button: one retry on a fresh snapshot of the same picker,
                    // the step's target re-resolved there and still the same control.
                    if matches!(&after, Err(error) if error.code == "stale") {
                        let fresh = self
                            .act_for(&canceled, run_id, runtime, |ops| ops.snapshot())
                            .map_err(|error| failed(step, error))?;
                        same_picker(&pinned, &fresh).map_err(|error| failed(step, error))?;
                        let again =
                            (route.locate)(&fresh).map_err(|miss| failed(step, miss.error))?;
                        same_control(&snapshot, &target, &fresh, &again)
                            .map_err(|error| failed(step, error))?;
                        if step == "choose" {
                            self.prove_only(&name, row)
                                .map_err(|error| failed(step, error))?;
                        }
                        check(step)?;
                        let dialog = fresh["dialog"].clone();
                        after = self
                            .act_for(&canceled, run_id, runtime, |ops| ops.click(&dialog, &again));
                    }
                    let after = after.map_err(|error| failed(step, error))?;
                    if route.closes {
                        if !after.get("dialog").is_none_or(Value::is_null) {
                            return Err(failed(
                                step,
                                OperatorError::new(
                                    "failed",
                                    "the picker stayed up after choosing the document",
                                ),
                            ));
                        }
                        return Ok(());
                    }
                    same_picker(&pinned, &after).map_err(|error| failed(step, error))?;
                    snapshot = if after.get("nodes").is_some() {
                        after
                    } else {
                        self.act_for(&canceled, run_id, runtime, |ops| ops.snapshot())
                            .map_err(|error| failed(step, error))?
                    };
                    at += 1;
                }
                Err(failed(
                    "choose",
                    OperatorError::new("failed", "the route ended with the picker still up"),
                ))
            }
        }
    }

    /// For a store whose saves the session removes: the one document of `name` newer than the
    /// dialog, right after the picker closed. `None` leaves the save for the attempt to report.
    fn made_by_save(&self, token: &str, request_id: &str, name: &str) -> Option<u64> {
        let store = self
            .operator
            .documents()
            .filter(|store| store.removes_saves())?;
        let baseline = {
            let mut book = self.lock();
            Self::drive_mut(&mut book, token, request_id)?
                .baseline
                .clone()?
        };
        let rows = store.named(name).ok()?;
        match rows.as_slice() {
            [only] if baseline.is_new(only.id) => {
                store.adopt(only.id, name);
                Some(only.id)
            }
            _ => None,
        }
    }

    /// The fixture is the one document of its name, the row it was created as.
    fn prove_only(&self, name: &str, row: u64) -> Result<(), OperatorError> {
        let store = self
            .operator
            .documents()
            .ok_or_else(|| OperatorError::new("unsupported", "no documents"))?;
        match store.named(name)? {
            rows if rows.len() == 1 && rows[0].id == row => Ok(()),
            rows => Err(OperatorError::new(
                "failed",
                format!(
                    "Downloads holds {} documents named {name:?}; the fixture is not the only one",
                    rows.len()
                ),
            )),
        }
    }

    /// No dialog of the app is up, and for a save, the newest document.
    fn arm(
        &self,
        run_id: &str,
        runtime: u64,
        answer: &WireShown,
        canceled: &AtomicBool,
    ) -> Result<Option<Baseline>, WireError> {
        match self.act_for(canceled, run_id, runtime, |ops| ops.snapshot()) {
            Ok(snapshot) => {
                return Err(refuse(
                    code::DIALOG_PRESENT,
                    format!(
                        "a {} dialog of the app is already up",
                        snapshot
                            .pointer("/dialog/class")
                            .and_then(Value::as_str)
                            .unwrap_or("system")
                    ),
                ));
            }
            Err(error) if error.code == "not_found" => {}
            Err(error) if error.code == code::DIALOG_NOT_OWNED => {
                return Err(refuse(code::DIALOG_PRESENT, error.message));
            }
            Err(error) => return Err(wire(error)),
        }
        if matches!(answer, WireShown::Save { .. }) {
            Ok(Some(self.documents()?.baseline().map_err(wire)?))
        } else {
            Ok(None)
        }
    }

    /// A pressed save whose outcome this session never saw. Nothing proves
    /// which document it made, so nothing is removed: the attempt reports it.
    fn unreported(&self, drive: &Drive) -> Option<String> {
        if !drive.pressed {
            return None;
        }
        let name = drive
            .confirmed
            .as_deref()
            .or_else(|| field(&drive.request, "suggestedName"))
            .unwrap_or("the file");
        Some(format!(
            "the shown save of {name:?} reported no outcome; a document it may have made in Downloads was not removed"
        ))
    }

    /// A save outcome for an attempt already over: delete exactly the
    /// document its grant names, if it is the save's.
    fn reclaim_late(&self, drive: &Drive, outcome: &WireOutcome) -> Result<String, WireError> {
        let WireOutcome::Ok { name, grant } = outcome else {
            return Ok("the attempt had ended; nothing was saved".into());
        };
        if !matches!(drive.answer, WireShown::Save { .. }) {
            return Ok("the attempt had ended; an open saves nothing".into());
        }
        // Proof is the drive's own record of the save together with the app's grant.
        if drive.status != Some(DriveStatus::Performed) || drive.confirmed.as_ref() != Some(name) {
            return Err(refuse(
                code::CLEANUP_FAILED,
                format!(
                    "a save of {name:?} completed after its attempt ended, and the operator has no record of saving it; nothing was removed"
                ),
            ));
        }
        let store = self.documents()?;
        let Placed::Row(id) = store.place(grant) else {
            return Err(refuse(
                code::CLEANUP_FAILED,
                format!(
                    "a save of {name:?} completed after its attempt ended, and its grant {grant} names no document the operator can remove; it was left"
                ),
            ));
        };
        // Where saves are removed, only the row the drive saw made; elsewhere a row newer than
        // the dialog.
        if store.removes_saves() && drive.made != Some(id) {
            return Err(refuse(
                code::CLEANUP_FAILED,
                format!(
                    "a late save of {name:?} names a document the drive did not see made; nothing was removed"
                ),
            ));
        }
        if !drive
            .baseline
            .as_ref()
            .is_some_and(|baseline| baseline.is_new(id))
        {
            return Err(refuse(
                code::CLEANUP_FAILED,
                format!(
                    "a late save of {name:?} names a document older than its dialog; nothing was removed"
                ),
            ));
        }
        match store.row(id).map_err(wire)? {
            Some(row) if row.name == *name => {
                store.remove(id).map_err(|error| {
                    refuse(
                        code::CLEANUP_FAILED,
                        format!("a save of {name:?} completed after its attempt ended and was not removed: {}", error.message),
                    )
                })?;
                Ok(format!(
                    "a save of {name:?} completed after its attempt ended; the operator removed it"
                ))
            }
            Some(row) => Err(refuse(
                code::CLEANUP_FAILED,
                format!(
                    "a late save names {:?}, not {name:?}; nothing was removed",
                    row.name
                ),
            )),
            None => Ok(format!("a late save of {name:?} is already gone")),
        }
    }
}

impl OperatorPresentation for Presentations {
    fn claim(&self, runtime: u64, params: ClaimParams) -> Result<ClaimResult, WireError> {
        if !self.operator.run_holds_for(&params.run_id, runtime) {
            return Err(refuse(
                code::UNAVAILABLE,
                format!(
                    "run {} does not hold the dialog operator on this connection; `requires: {{ systemDialogs: true }}` ensures it first",
                    params.run_id
                ),
            ));
        }
        let (token, documents) = {
            let mut book = self.lock();
            if let Some((id, _)) = book.tokens.iter().find(|(_, token)| {
                token.ended.is_none()
                    && token.run_id == params.run_id
                    && token.attempt == params.attempt
                    && token.epoch == params.runtime_epoch
                    && token.runtime == runtime
            }) {
                return Ok(ClaimResult { token: id.clone() });
            }
            // Any other token of the run is superseded; the same attempt's
            // fixtures move to the new one (a reconnect claims anew).
            let older: Vec<String> = book
                .tokens
                .iter()
                .filter(|(_, token)| token.ended.is_none() && token.run_id == params.run_id)
                .map(|(id, _)| id.clone())
                .collect();
            let mut carried = HashMap::new();
            let mut stale = Vec::new();
            for id in older {
                let same_attempt = book
                    .tokens
                    .get(&id)
                    .is_some_and(|t| t.attempt == params.attempt);
                if same_attempt && let Some(held) = book.tokens.get_mut(&id) {
                    carried.extend(held.documents.drain());
                }
                stale.extend(self.end(&mut book, &id, Ended::Superseded));
            }
            let mut bytes = [0u8; 12];
            rand::Rng::fill_bytes(&mut rand::rng(), &mut bytes);
            let token = format!("tok-{}", super::frame::hex(&bytes));
            book.next += 1;
            let minted = book.next;
            book.tokens.insert(
                token.clone(),
                Token {
                    run_id: params.run_id,
                    attempt: params.attempt,
                    epoch: params.runtime_epoch,
                    runtime,
                    drives: Vec::new(),
                    documents: carried,
                    saves: Vec::new(),
                    canceled_early: HashSet::new(),
                    ended: None,
                    ended_order: 0,
                    minted,
                },
            );
            (token, stale)
        };
        self.remove_later(documents);
        Ok(ClaimResult { token })
    }

    fn present(&self, runtime: u64, params: PresentParams) -> Result<PresentResult, WireError> {
        let platform = self.operator.platform_id().to_string();
        let row = support(&platform, &params.kind).ok_or_else(|| {
            refuse(
                "unsupported",
                format!("{platform} has no row for {}", params.kind),
            )
        })?;
        let suggested = field(&params.request, "suggestedName");
        let shape = match &params.answer {
            WireShown::Save { name: None } => ShownAnswerShape::SaveSuggested,
            WireShown::Save { name: Some(name) } => {
                check_name(name).map_err(|why| refuse("usage", why))?;
                if row.shown.contains(&ShownAnswerShape::SaveNamed) {
                    ShownAnswerShape::SaveNamed
                } else {
                    if suggested != Some(name.as_str()) {
                        return Err(refuse(
                            "unsupported",
                            format!("{platform} saves only under the app's suggested name"),
                        ));
                    }
                    ShownAnswerShape::SaveNamedAsSuggested
                }
            }
            WireShown::Open { .. } => ShownAnswerShape::OpenOne,
            WireShown::Cancel(true) => ShownAnswerShape::Cancel,
            WireShown::Cancel(false) => return Err(refuse("usage", "`cancel` must be true")),
        };
        if !row.shown.contains(&shape) || class_of(&params.kind).is_none() {
            return Err(refuse(
                "unsupported",
                format!(
                    "{platform} cannot answer `{}` on screen that way",
                    params.kind
                ),
            ));
        }
        let request_id = params.request_id.clone();
        // Admission and the reservation are one step: a second present, a
        // cancel or the token's end all see the reserved drive.
        let (run_id, canceled) = {
            let mut book = self.lock();
            if book
                .tokens
                .values()
                .any(|token| token.drives.iter().any(|drive| drive.status.is_none()))
            {
                return Err(refuse(
                    code::DIALOG_PRESENT,
                    "another shown answer is still being driven",
                ));
            }
            let held = self.live(&mut book, runtime, &params.token)?;
            if let WireShown::Open { document } = &params.answer
                && !held.documents.contains_key(document)
            {
                return Err(refuse(
                    "usage",
                    format!("{document} was not created under this token"),
                ));
            }
            if held.canceled_early.contains(&request_id) {
                return Err(refuse(
                    "canceled",
                    format!("{request_id} was canceled before it arrived"),
                ));
            }
            if held
                .drives
                .iter()
                .any(|drive| drive.request_id == request_id)
            {
                return Err(refuse(
                    "usage",
                    format!("{request_id} was already presented"),
                ));
            }
            let canceled = Arc::new(AtomicBool::new(false));
            held.drives.push(Drive {
                request_id: request_id.clone(),
                kind: params.kind.clone(),
                answer: params.answer.clone(),
                request: params.request.clone(),
                baseline: None,
                status: None,
                step: "arm".into(),
                error: None,
                started: Instant::now(),
                elapsed: Duration::ZERO,
                canceled: Arc::clone(&canceled),
                pressed: false,
                confirmed: None,
                made: None,
                completed: false,
                accounted: false,
            });
            (held.run_id.clone(), canceled)
        };
        let armed = self.arm(&run_id, runtime, &params.answer, &canceled);
        let mut book = self.lock();
        let unarm = |book: &mut Book| {
            if let Some(held) = book.tokens.get_mut(&params.token) {
                held.drives.retain(|drive| drive.request_id != request_id);
            }
            self.changed.notify_all();
        };
        let baseline = match armed {
            Ok(baseline) => baseline,
            Err(error) => {
                unarm(&mut book);
                return Err(error);
            }
        };
        // Every admission check again: the token, its run's hold and the cancel.
        if let Err(error) = self.live(&mut book, runtime, &params.token) {
            unarm(&mut book);
            return Err(error);
        }
        if canceled.load(Ordering::SeqCst) {
            unarm(&mut book);
            return Err(refuse(
                "canceled",
                format!("{request_id} was canceled while arming"),
            ));
        }
        if let Some(drive) = Self::drive_mut(&mut book, &params.token, &request_id) {
            drive.baseline = baseline;
            drive.step = "await".into();
        }
        drop(book);
        self.spawn_drive(params.token.clone(), request_id.clone(), run_id, runtime);
        Ok(PresentResult {
            armed: true,
            request_id,
        })
    }

    fn cancel(&self, runtime: u64, params: CancelParams) -> Result<Value, WireError> {
        {
            let mut book = self.lock();
            let held = book
                .tokens
                .get_mut(&params.token)
                .filter(|held| held.runtime == runtime)
                .ok_or_else(|| refuse(code::TOKEN_STALE, "this connection holds no such token"))?;
            match held
                .drives
                .iter()
                .find(|drive| drive.request_id == params.request_id)
            {
                Some(drive) => drive.canceled.store(true, Ordering::SeqCst),
                None => {
                    held.canceled_early.insert(params.request_id.clone());
                    return Ok(json!({ "state": "canceled" }));
                }
            }
        }
        let book = self.wait(DRAIN_WAIT, |book| {
            book.tokens
                .get(&params.token)
                .and_then(|held| {
                    held.drives
                        .iter()
                        .find(|d| d.request_id == params.request_id)
                })
                .is_none_or(|drive| drive.status.is_some())
        });
        let state = book
            .tokens
            .get(&params.token)
            .and_then(|held| {
                held.drives
                    .iter()
                    .find(|d| d.request_id == params.request_id)
            })
            .map(|drive| match drive.status {
                None => UNSETTLED,
                Some(DriveStatus::Performed) => "performed",
                Some(DriveStatus::Failed) => "failed",
                Some(DriveStatus::Canceled) => "canceled",
            })
            .unwrap_or("canceled");
        Ok(json!({ "state": state }))
    }

    fn complete(&self, runtime: u64, params: CompleteParams) -> Result<CompleteResult, WireError> {
        let late = {
            let book = self.lock();
            let held = book.tokens.get(&params.token).ok_or_else(|| {
                refuse(
                    code::TOKEN_STALE,
                    "this dev session did not mint that token",
                )
            })?;
            let drive = held
                .drives
                .iter()
                .find(|d| d.request_id == params.request_id)
                .ok_or_else(|| refuse("not_found", format!("no drive {}", params.request_id)))?;
            if held.ended.is_none() && held.runtime != runtime {
                return Err(refuse(
                    code::TOKEN_STALE,
                    "the token was claimed on another connection of the app",
                ));
            }
            // An ended token's late outcome may come on the app's new connection.
            held.ended.is_some().then(|| drive.clone())
        };
        if let Some(drive) = late {
            // The attempt is over: what this save made must not stay behind.
            let done = self.reclaim_late(&drive, &params.outcome)?;
            eprintln!("[lingxia dev] {done}");
            {
                let mut book = self.lock();
                if let Some(drive) = Self::drive_mut(&mut book, &params.token, &params.request_id) {
                    drive.accounted = true;
                    drive.completed = true;
                }
            }
            return Err(refuse(
                code::TOKEN_STALE,
                format!("the attempt had ended: {done}"),
            ));
        }
        let mut book = self.wait(COMPLETE_WAIT, |book| {
            Self::running_one(book, &params.token, &params.request_id).is_none()
        });
        let documents = self.operator.documents();
        let held = book.tokens.get_mut(&params.token).expect("checked above");
        let grant_of = |id: &str| {
            held.documents
                .get(id)
                .and_then(|doc| documents.map(|store| store.grant(doc.row)))
        };
        let (wanted_grant, wanted_row) = match held
            .drives
            .iter()
            .find(|d| d.request_id == params.request_id)
            .map(|d| &d.answer)
        {
            Some(WireShown::Open { document }) => (
                grant_of(document),
                held.documents.get(document).map(|doc| doc.row),
            ),
            _ => (None, None),
        };
        let drive = held
            .drives
            .iter_mut()
            .find(|drive| drive.request_id == params.request_id)
            .expect("checked above");
        drive.completed = true;
        if drive.status.is_none() {
            drive.canceled.store(true, Ordering::SeqCst);
            drive.status = Some(DriveStatus::Failed);
            drive.elapsed = drive.started.elapsed();
            drive.error = Some(DriveError {
                code: "timeout".into(),
                message: format!(
                    "the app's call settled while the drive was still at `{}`",
                    drive.step
                ),
            });
        }
        let mut saved = None;
        if drive.status == Some(DriveStatus::Performed) {
            let mismatch = match (&drive.answer, &params.outcome) {
                (WireShown::Cancel(_), WireOutcome::Canceled) => None,
                (WireShown::Save { .. }, WireOutcome::Ok { name, grant }) => {
                    let confirmed = drive.confirmed.clone().unwrap_or_default();
                    // A row must be newer than the dialog; a save's download id is the
                    // dialog's own answer to the press this drive made.
                    let removes = documents.is_some_and(|store| store.removes_saves());
                    let fresh = match documents.map(|store| store.place(grant)) {
                        // A store the session removes saves from: only the row seen made.
                        Some(Placed::Row(id)) if removes => {
                            let made = drive.made == Some(id);
                            if made && *name == confirmed {
                                saved = Some(Document {
                                    row: id,
                                    name: name.clone(),
                                });
                            }
                            made
                        }
                        Some(Placed::Row(id)) => drive
                            .baseline
                            .as_ref()
                            .is_some_and(|baseline| baseline.is_new(id)),
                        Some(Placed::Opaque) => true,
                        _ => false,
                    };
                    if *name != confirmed {
                        Some(format!(
                            "the app got {name:?}, the operator saved {confirmed:?}"
                        ))
                    } else if !fresh {
                        Some(format!(
                            "the app's grant {grant} names no document the dialog made"
                        ))
                    } else {
                        None
                    }
                }
                (WireShown::Open { .. }, WireOutcome::Ok { grant, .. }) => {
                    let decode = super::android::percent_decode;
                    // The grant names the fixture, and it is still the row the fixture was made as.
                    let placed = documents.map(|store| store.place(grant));
                    match (&wanted_grant, wanted_row, placed) {
                        (Some(wanted), Some(row), Some(Placed::Row(id)))
                            if decode(wanted) == decode(grant) && id == row =>
                        {
                            None
                        }
                        _ => Some("the app's grant is not the fixture document's".into()),
                    }
                }
                (_, outcome) => Some(format!("the app's call ended {outcome:?}")),
            };
            if let Some(why) = mismatch {
                drive.status = Some(DriveStatus::Failed);
                drive.step = "verify".into();
                drive.error = Some(DriveError {
                    code: OUTCOME_MISMATCH.into(),
                    message: why,
                });
            }
        }
        let report = drive.report();
        if report.status == DriveStatus::Performed
            && let Some(saved) = saved
            && documents.is_some_and(|store| store.removes_saves())
        {
            held.saves.push(saved);
        }
        self.changed.notify_all();
        Ok(CompleteResult { drive: report })
    }

    fn settle(&self, runtime: u64, params: TokenParams) -> Result<SettleResult, WireError> {
        let run_id = {
            let mut book = self.lock();
            self.live(&mut book, runtime, &params.token)?.run_id.clone()
        };
        let mut result = SettleResult::default();
        let unreported: Vec<Drive> = {
            let mut book = self.wait(DRAIN_WAIT, |book| !Self::running(book, &params.token));
            let Some(held) = book.tokens.get_mut(&params.token) else {
                return Err(refuse(code::TOKEN_STALE, "the token ended while settling"));
            };
            for drive in &mut held.drives {
                if drive.status.is_none() {
                    drive.canceled.store(true, Ordering::SeqCst);
                    result.failures.push(format!(
                        "the drive {} was still at `{}`",
                        drive.request_id, drive.step
                    ));
                }
            }
            result.drives = held.drives.iter().map(Drive::report).collect();
            held.drives
                .iter_mut()
                .filter(|drive| drive.pressed && !drive.completed && !drive.accounted)
                .map(|drive| {
                    drive.accounted = true;
                    drive.clone()
                })
                .collect()
        };
        match self.dismiss_for(&params.token, &run_id, runtime) {
            Ok(dismissed) => result.dismissed = dismissed,
            Err(error) if error.code == code::DIALOG_NOT_OWNED || error.code == "ambiguous" => {
                result.failures.push(format!(
                    "a dialog is up that is not provably the app's: {}",
                    error.message
                ));
            }
            Err(error) => result.failures.push(format!(
                "whether a dialog of the app is up is unknown: {}",
                error.message
            )),
        }
        for drive in &unreported {
            if let Some(why) = self.unreported(drive) {
                result.failures.push(why);
            }
        }
        let saves = {
            let mut book = self.lock();
            book.tokens
                .get_mut(&params.token)
                .map(|held| std::mem::take(&mut held.saves))
                .unwrap_or_default()
        };
        if let Some(store) = self.operator.documents() {
            for save in saves {
                if let Err(error) = store.remove(save.row) {
                    result.failures.push(format!(
                        "the saved document {:?} was not removed: {}",
                        save.name, error.message
                    ));
                }
            }
        }
        Ok(result)
    }

    fn release(&self, runtime: u64, params: TokenParams) -> Result<ReleaseResult, WireError> {
        // Ended before the lock is left: a successor claim or present sees it
        // gone, and its dismissal is fenced against the successor.
        let (run_id, canceled, documents) = {
            let mut book = self.lock();
            let held = book
                .tokens
                .get(&params.token)
                .filter(|held| held.runtime == runtime)
                .ok_or_else(|| refuse(code::TOKEN_STALE, "this connection holds no such token"))?;
            if held.ended.is_some() {
                return Ok(ReleaseResult::default());
            }
            let run_id = held.run_id.clone();
            let canceled = held
                .drives
                .iter()
                .filter(|drive| drive.status.is_none())
                .count() as u64;
            let documents = self.end(&mut book, &params.token, Ended::Released);
            (run_id, canceled, documents)
        };
        drop(self.wait(DRAIN_WAIT, |book| !Self::running(book, &params.token)));
        let dismissed = self
            .dismiss_for(&params.token, &run_id, runtime)
            .unwrap_or(false);
        let unreported: Vec<Drive> = {
            let mut book = self.lock();
            book.tokens
                .get_mut(&params.token)
                .map(|held| {
                    held.drives
                        .iter_mut()
                        .filter(|drive| drive.pressed && !drive.completed && !drive.accounted)
                        .map(|drive| {
                            drive.accounted = true;
                            drive.clone()
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        for drive in &unreported {
            if let Some(why) = self.unreported(drive) {
                eprintln!("[lingxia dev] {why}");
            }
        }
        self.remove_later(documents);
        Ok(ReleaseResult {
            canceled,
            dismissed,
        })
    }

    fn document_create(
        &self,
        runtime: u64,
        params: DocumentCreateParams,
    ) -> Result<DocumentCreated, WireError> {
        if !supports_documents(self.operator.platform_id()) {
            return Err(refuse(
                "unsupported",
                format!("{} has no fixture documents", self.operator.platform_id()),
            ));
        }
        check_name(&params.name).map_err(|why| refuse("usage", why))?;
        if params.text.len() > MAX_DOCUMENT_BYTES {
            return Err(refuse(
                "usage",
                format!("a document holds at most {MAX_DOCUMENT_BYTES} bytes"),
            ));
        }
        self.live(&mut self.lock(), runtime, &params.token)?;
        let store = self.documents()?;
        let row = store.create(&params.name, &params.text).map_err(wire)?;
        let mut book = self.lock();
        book.next += 1;
        let id = format!("doc-{}", book.next);
        match self.live(&mut book, runtime, &params.token) {
            Ok(held) => {
                held.documents.insert(
                    id.clone(),
                    Document {
                        row: row.id,
                        name: row.name.clone(),
                    },
                );
            }
            Err(error) => {
                drop(book);
                let _ = store.remove(row.id);
                return Err(error);
            }
        }
        Ok(DocumentCreated {
            id,
            grant: store.grant(row.id),
            name: row.name,
        })
    }

    fn document_write(&self, runtime: u64, params: DocumentWriteParams) -> Result<(), WireError> {
        if params.text.len() > MAX_DOCUMENT_BYTES {
            return Err(refuse(
                "usage",
                format!("a document holds at most {MAX_DOCUMENT_BYTES} bytes"),
            ));
        }
        let row = {
            let mut book = self.lock();
            let held = self.live(&mut book, runtime, &params.token)?;
            held.documents
                .get(&params.id)
                .map(|doc| doc.row)
                .ok_or_else(|| {
                    refuse(
                        "not_found",
                        format!("{} is not a document of this token", params.id),
                    )
                })?
        };
        self.documents()?.write(row, &params.text).map_err(wire)
    }

    fn document_remove(&self, runtime: u64, params: DocumentRemoveParams) -> Result<(), WireError> {
        let row = {
            let mut book = self.lock();
            let held = self.live(&mut book, runtime, &params.token)?;
            held.documents
                .get(&params.id)
                .map(|doc| doc.row)
                .ok_or_else(|| {
                    refuse(
                        "not_found",
                        format!("{} is not a document of this token", params.id),
                    )
                })?
        };
        self.documents()?.remove(row).map_err(wire)?;
        let mut book = self.lock();
        if let Some(held) = book.tokens.get_mut(&params.token) {
            held.documents.remove(&params.id);
        }
        Ok(())
    }
}

impl Presentations {
    fn running_one<'a>(book: &'a Book, token: &str, request_id: &str) -> Option<&'a Drive> {
        book.tokens
            .get(token)?
            .drives
            .iter()
            .find(|drive| drive.request_id == request_id && drive.status.is_none())
    }
}

#[cfg(test)]
#[path = "present_tests.rs"]
mod tests;
