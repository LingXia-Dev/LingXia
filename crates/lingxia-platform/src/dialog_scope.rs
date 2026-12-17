//! [`presented`]: the one wrap around every call that raises OS UI.
//!
//! Without the `dev` feature it is `call().await`. With it, the wrap takes the
//! head of the app's answer queue for the kind before the platform runs:
//! a booked answer is read by the platform hook inside the scope, a shown
//! answer is armed with the dev session first, and every scope that will show
//! real UI holds one host-wide presentation gate until its call settles.

use lingxia_error::Error;
use serde_json::Value;
use std::future::Future;

/// How the platform's call ended, as the dev session verifies a shown answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogOutcome {
    Chosen { name: String, grant: String },
    Dismissed,
    Failed { code: String, message: String },
}

impl DialogOutcome {
    pub fn failed(error: &Error) -> Self {
        Self::Failed {
            code: error.code().to_string(),
            message: error.message().to_string(),
        }
    }
}

/// The queues a `kind` dialog reads, in order: a camera capture takes a
/// `pick.media` booking when no `pick.capture` one is queued.
pub fn queue_kinds(kind: &'static str) -> &'static [&'static str] {
    match kind {
        "pick.capture" => &["pick.capture", "pick.media"],
        "pick.file" => &["pick.file"],
        "pick.file.readwrite" => &["pick.file.readwrite"],
        "pick.saveFile" => &["pick.saveFile"],
        "pick.directory" => &["pick.directory"],
        "openFile" => &["openFile"],
        "pick.media" => &["pick.media"],
        "pick.code" => &["pick.code"],
        "share" => &["share"],
        "openExternal" => &["openExternal"],
        _ => &[],
    }
}

/// Make and run the call that raises a `kind` dialog for `appid` inside its
/// dialog scope. `call` runs inside it too: a platform that reads its answer
/// when the call is made, not when it is polled, still reads this app's.
/// `request` describes the call for a shown answer's dev session
/// (`suggestedName`, `filters`); `outcome` reports how it ended.
pub async fn presented<U, F: Future<Output = Result<U, Error>>>(
    appid: &str,
    kind: &'static str,
    request: impl FnOnce() -> Value,
    outcome: impl FnOnce(&Result<U, Error>) -> DialogOutcome,
    call: impl FnOnce() -> F,
) -> Result<U, Error> {
    #[cfg(feature = "dev")]
    {
        dev::presented(appid, kind, request, outcome, call).await.0
    }
    #[cfg(not(feature = "dev"))]
    {
        let _ = (appid, kind, request, outcome);
        call().await
    }
}

/// [`presented`] for a call whose result holds something to give back. Under a
/// shown answer the result reaches the caller only once it is verified as the
/// arranged one; otherwise the caller gets why and the result goes to `release`.
pub async fn presented_refusable<U, F, R>(
    appid: &str,
    kind: &'static str,
    request: impl FnOnce() -> Value,
    outcome: impl FnOnce(&Result<U, Error>) -> DialogOutcome,
    call: impl FnOnce() -> F,
    release: impl FnOnce(U) -> R,
) -> Result<U, Error>
where
    F: Future<Output = Result<U, Error>>,
    R: Future<Output = ()>,
{
    #[cfg(feature = "dev")]
    {
        match dev::presented(appid, kind, request, outcome, call).await {
            (Ok(value), Some(refusal)) => {
                release(value).await;
                Err(refusal)
            }
            (result, _) => result,
        }
    }
    #[cfg(not(feature = "dev"))]
    {
        let _ = (appid, kind, request, outcome, release);
        call().await
    }
}

#[cfg(feature = "dev")]
pub(crate) use dev::{scope_owner, scoped_take};

#[cfg(feature = "dev")]
mod dev {
    use super::*;
    use crate::system_answer::{
        self, CancelReason, Head, Owner, Presentation, Presenter, SystemDialogAnswer,
    };
    use std::cell::RefCell;
    use std::sync::{Arc, LazyLock};
    use std::time::Duration;

    /// Arming, the wait for the gate included.
    pub(super) const ARM_BOUND: Duration = Duration::from_secs(10);
    pub(super) const COMPLETE_BOUND: Duration = Duration::from_secs(5);

    /// Held by every scope that shows real UI, so no other picker of any app
    /// appears while a shown answer is driven.
    pub(super) static GATE: LazyLock<tokio::sync::Mutex<()>> =
        LazyLock::new(|| tokio::sync::Mutex::new(()));

    struct Slot {
        kind: &'static str,
        owner: Option<Owner>,
        state: SlotState,
    }

    enum SlotState {
        /// Nothing was booked: the real dialog, unanswered.
        Empty,
        Booked(SystemDialogAnswer),
        Consumed,
        /// Armed with the dev session: the real dialog, answered on screen.
        Shown,
    }

    tokio::task_local! {
        static SCOPE: RefCell<Slot>;
    }

    /// `take(kind)` inside a scope: `Some(answer)` (`Some(None)`: no booked
    /// answer here), or `None` outside any scope.
    pub(crate) fn scoped_take(kind: &str) -> Option<Option<SystemDialogAnswer>> {
        SCOPE
            .try_with(|slot| {
                let mut slot = slot.borrow_mut();
                if !queue_kinds(slot.kind).contains(&kind) {
                    let message = format!(
                        "a `{kind}` answer was read inside a `{}` dialog scope",
                        slot.kind
                    );
                    match &slot.owner {
                        Some(owner) => system_answer::report(owner, message),
                        None => log::error!("system dialog answer: {message}"),
                    }
                    return None;
                }
                match std::mem::replace(&mut slot.state, SlotState::Consumed) {
                    SlotState::Booked(answer) => Some(answer),
                    SlotState::Consumed => {
                        if let Some(owner) = &slot.owner {
                            system_answer::report(
                                owner,
                                format!("a second `{kind}` answer was read in one dialog scope"),
                            );
                        }
                        None
                    }
                    other => {
                        slot.state = other;
                        None
                    }
                }
            })
            .ok()
    }

    /// The owner of the booking the current scope took.
    pub(crate) fn scope_owner() -> Option<Owner> {
        SCOPE
            .try_with(|slot| slot.borrow().owner.clone())
            .ok()
            .flatten()
    }

    fn slot(kind: &'static str, owner: Option<Owner>, state: SlotState) -> RefCell<Slot> {
        RefCell::new(Slot { kind, owner, state })
    }

    pub(super) async fn presented<U, F: Future<Output = Result<U, Error>>>(
        appid: &str,
        kind: &'static str,
        request: impl FnOnce() -> Value,
        outcome: impl FnOnce(&Result<U, Error>) -> DialogOutcome,
        call: impl FnOnce() -> F,
    ) -> (Result<U, Error>, Option<Error>) {
        match system_answer::take_head(appid, queue_kinds(kind)) {
            Head::Booked(owner, answer) => {
                let scope = slot(kind, Some(owner.clone()), SlotState::Booked(answer));
                let (result, unread) = SCOPE
                    .scope(scope, async move {
                        let result = call().await;
                        let unread =
                            SCOPE.with(|slot| matches!(slot.borrow().state, SlotState::Booked(_)));
                        (result, unread)
                    })
                    .await;
                if unread {
                    system_answer::report(
                        &owner,
                        format!(
                            "a booked `{kind}` answer was taken but the platform never read it"
                        ),
                    );
                }
                (result, None)
            }
            Head::Empty => {
                let _gate = GATE.lock().await;
                let result = SCOPE
                    .scope(
                        slot(kind, None, SlotState::Empty),
                        async move { call().await },
                    )
                    .await;
                (result, None)
            }
            Head::Shown(id, owner) => {
                // Fails closed: only an affirmative verification clears it.
                let mut refusal = Some(Error::invalid_state(
                    "the shown answer's outcome was not verified",
                ));
                let result =
                    shown(appid, kind, id, owner, request, outcome, call, &mut refusal).await;
                (result, refusal)
            }
        }
    }

    /// Cancels a shown answer that never reached `complete`, also when the
    /// presenting future is dropped. It holds the gate until the dev session has
    /// let go of the drive.
    struct Pending {
        presenter: Arc<dyn Presenter>,
        id: u64,
        armed: Option<system_answer::Armed>,
        live: bool,
        gate: Option<tokio::sync::MutexGuard<'static, ()>>,
    }

    impl Pending {
        /// Ends the answer and its drive, then lets the next dialog present.
        async fn fail(mut self, why: CancelReason) {
            self.end(why);
            abandon(&*self.presenter, self.id, why).await;
            self.gate.take();
        }

        fn end(&mut self, why: CancelReason) {
            self.live = false;
            self.presenter.cancel(self.id, self.armed.as_ref(), why);
            system_answer::finish(self.id);
        }
    }

    impl Drop for Pending {
        fn drop(&mut self) {
            if !self.live {
                return;
            }
            self.end(CancelReason::Dropped);
            let presenter = self.presenter.clone();
            let (id, gate) = (self.id, self.gate.take());
            // The gate goes only once the dev session lets go of the drive.
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    abandon(&*presenter, id, CancelReason::Dropped).await;
                    drop(gate);
                });
            }
        }
    }

    /// Bounded: the gate is held meanwhile.
    async fn abandon(presenter: &dyn Presenter, id: u64, why: CancelReason) {
        let _ = tokio::time::timeout(COMPLETE_BOUND, presenter.abandon(id, why)).await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn shown<U, F: Future<Output = Result<U, Error>>>(
        appid: &str,
        kind: &'static str,
        id: u64,
        owner: Owner,
        request: impl FnOnce() -> Value,
        outcome: impl FnOnce(&Result<U, Error>) -> DialogOutcome,
        call: impl FnOnce() -> F,
        refusal: &mut Option<Error>,
    ) -> Result<U, Error> {
        let Some(presenter) = system_answer::presenter() else {
            system_answer::finish(id);
            system_answer::report(&owner, format!("a shown `{kind}` answer had no presenter"));
            return Err(Error::invalid_state(
                "this host cannot answer system dialogs on screen",
            ));
        };
        let mut pending = Pending {
            presenter: presenter.clone(),
            id,
            armed: None,
            live: true,
            gate: None,
        };
        let deadline = tokio::time::Instant::now() + ARM_BOUND;
        let Ok(gate) = tokio::time::timeout_at(deadline, GATE.lock()).await else {
            pending.fail(CancelReason::ArmFailed).await;
            return Err(Error::timeout(format!(
                "another system dialog stayed up: the shown `{kind}` answer was not armed within {} s",
                ARM_BOUND.as_secs()
            )));
        };
        pending.gate = Some(gate);
        let presentation = Presentation {
            kind,
            appid: appid.to_string(),
            request: request(),
        };
        let armed = match tokio::time::timeout_at(deadline, presenter.arm(id, presentation)).await {
            Ok(Ok(armed)) => armed,
            Ok(Err(error)) => {
                pending.fail(CancelReason::ArmFailed).await;
                return Err(error);
            }
            Err(_) => {
                pending.fail(CancelReason::ArmFailed).await;
                return Err(Error::timeout(format!(
                    "the dev session did not arm the shown `{kind}` answer within {} s",
                    ARM_BOUND.as_secs()
                )));
            }
        };
        pending.armed = Some(armed.clone());
        let authority = presenter.clone();
        if !system_answer::confirm_presented(id, || authority.authorize(id)) {
            pending.fail(CancelReason::Revoked).await;
            return Err(Error::invalid_state(
                "the test that booked this answer has ended",
            ));
        }
        presenter.presented(id);
        let result = SCOPE
            .scope(slot(kind, Some(owner), SlotState::Shown), async move {
                call().await
            })
            .await;
        let outcome = outcome(&result);
        match tokio::time::timeout(COMPLETE_BOUND, presenter.complete(armed.clone(), outcome)).await
        {
            Ok(verdict) => *refusal = verdict.err(),
            Err(_) => {
                pending.fail(CancelReason::CompletionLost).await;
                return result;
            }
        }
        pending.live = false;
        system_answer::finish(id);
        drop(pending);
        result
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests;
