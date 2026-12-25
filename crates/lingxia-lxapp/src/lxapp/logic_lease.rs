//! Logic with no page: starting an lxapp's Logic windowless, and the leases that keep a
//! Logic context alive.

use super::*;
use std::future::Future;
use std::pin::Pin;

/// How long a user open waits, over all preempted sessions, for a worker to come back.
const PREEMPT_BUDGET: Duration = Duration::from_secs(2);
/// A session never shown is destroyed this long after its last lease drops.
const NEVER_PRESENTED_TTL: Duration = Duration::from_secs(60);
/// Orders launcher-started sessions by when they were started; 0 marks none.
static NEXT_WINDOWLESS_START: AtomicU64 = AtomicU64::new(1);

/// The leases on one Logic context of a session.
#[derive(Default)]
pub(crate) struct LeaseBook {
    context: u64,
    count: usize,
}

/// Keeps one Logic context of an lxapp alive: while a lease lives, no delayed destroy ends it.
/// Restart, channel switch, quarantine and a user open that needs its worker (leased sessions go
/// last) still do, and so does low memory: an app once shown is evicted like any other, one
/// never shown only when nothing else was; [`Self::is_live`] then turns false. Send. When the
/// last lease drops, a session never shown is destroyed 60 s later.
pub struct LogicLease {
    app: Weak<LxApp>,
    context: u64,
    held: bool,
}

impl std::fmt::Debug for LogicLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogicLease")
            .field("context", &self.context)
            .field("live", &self.is_live())
            .finish()
    }
}

impl LogicLease {
    /// A lease on context `context` of `app`; dead when that is no longer its live context.
    pub(crate) fn bind(app: &Weak<LxApp>, context: u64) -> Self {
        let held = app.upgrade().is_some_and(|app| app.add_lease(context));
        Self {
            app: app.clone(),
            context,
            held,
        }
    }

    /// Whether the context it was bound to is still the app's live Logic.
    pub fn is_live(&self) -> bool {
        self.held
            && self
                .app
                .upgrade()
                .is_some_and(|app| app.logic_is(self.context))
    }

    /// The app id whose Logic it keeps.
    pub fn app_id(&self) -> Option<String> {
        self.app.upgrade().map(|app| app.appid.clone())
    }
}

impl Drop for LogicLease {
    fn drop(&mut self) {
        if self.held
            && let Some(app) = self.app.upgrade()
        {
            app.release_lease(self.context);
        }
    }
}

impl LxApp {
    /// Whether `context` is this session's live Logic context.
    pub(crate) fn logic_is(&self, context: u64) -> bool {
        context != 0
            && self.logic_context.load(Ordering::SeqCst) == context
            && !self.session.is_cancelled()
    }

    fn add_lease(&self, context: u64) -> bool {
        let mut book = self
            .logic_leases
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.logic_is(context) {
            return false;
        }
        if book.context != context {
            *book = LeaseBook {
                context,
                ..Default::default()
            };
        }
        book.count += 1;
        true
    }

    fn release_lease(&self, context: u64) {
        let last = {
            let mut book = self
                .logic_leases
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if book.context != context || book.count == 0 {
                return;
            }
            book.count -= 1;
            book.count == 0
        };
        if last && self.logic_is(context) {
            self.after_last_lease();
        }
    }

    /// Started by `LogicLauncher::launch` and not shown since: the only sessions the
    /// windowless rules (60 s idle destroy, preemption, low-memory first) apply to.
    pub(crate) fn launcher_owned(&self) -> bool {
        self.windowless_start.load(Ordering::SeqCst) != 0
            && !self.is_home_lxapp
            && self.app_session_class() == AppSessionClass::StandardApp
    }

    /// The last lease dropped on a closed session: a launcher-started one goes in 60 s; any
    /// other gets back the warm window a lease deferred, and nothing else.
    fn after_last_lease(&self) {
        if self.status() != LxAppSessionStatus::Closed || !self.is_live_instance() {
            return;
        }
        let Some(manager) = get_lxapps_manager() else {
            return;
        };
        if self.launcher_owned() {
            manager.schedule_delayed_destroy_after(self.appid.clone(), NEVER_PRESENTED_TTL);
        } else if self.destroy_deferred.swap(false, Ordering::SeqCst) {
            manager.schedule_delayed_destroy(self.appid.clone());
        }
    }

    /// A failed open left a launcher-started session closed with nothing to end it (its last
    /// lease dropped while it was opening): it goes in 60 s, as when that lease dropped.
    pub(crate) fn after_failed_open(&self) {
        if self.launcher_owned()
            && !self.leased()
            && self.is_live_instance()
            && let Some(manager) = get_lxapps_manager()
            && manager.pending_destroy_delay(&self.appid).is_none()
        {
            manager.schedule_delayed_destroy_after(self.appid.clone(), NEVER_PRESENTED_TTL);
        }
    }

    /// The host shows this session: a destroy pending for it is cancelled first, so no timer
    /// can still take it for launcher-started once it is no longer; then it lives like any
    /// other app.
    pub(crate) fn mark_shown(&self) {
        if let Some(manager) = get_lxapps_manager() {
            manager.cancel_delayed_destroy(&self.appid);
        }
        self.destroy_deferred.store(false, Ordering::SeqCst);
        self.presented.store(true, Ordering::SeqCst);
        self.windowless_start.store(0, Ordering::SeqCst);
    }

    fn is_live_instance(&self) -> bool {
        get_lxapps_manager().is_some_and(|manager| {
            manager
                .lxapps
                .get(&self.appid)
                .is_some_and(|live| std::ptr::eq(live.value().as_ref(), self))
        })
    }

    /// Whether a lease holds the live Logic context.
    pub(crate) fn leased(&self) -> bool {
        let book = self
            .logic_leases
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        book.count > 0 && self.logic_is(book.context)
    }

    /// Queue `task` for Logic context `context`; it is dropped unrun once that context ended.
    pub(crate) fn call_in_logic(
        &self,
        context: u64,
        task: crate::appservice::LogicTask,
    ) -> Result<(), lingxia_error::Error> {
        if !self.logic_is(context) {
            return Err(lingxia_error::Error::invalid_state(
                "that Logic context has ended",
            ));
        }
        self.executor.call_in_logic(self.clone_arc(), context, task)
    }

    /// Starts Logic and `App.onLaunch` with no page or window.
    fn start_logic_without_page(&self) -> Result<(), lingxia_error::Error> {
        let _open = self
            .presentation_open_lock
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        if self.session.is_retired() {
            return Err(lingxia_error::Error::invalid_state(
                "LxApp instance has been terminated",
            ));
        }
        if self.session.is_cancelled() {
            self.session.revive();
        }
        let launched = self.logic_launched();
        let unseen = !self.presented.load(Ordering::SeqCst)
            && !matches!(
                self.status(),
                LxAppSessionStatus::Opened | LxAppSessionStatus::Opening
            );
        self.ensure_app_service_running()?;
        if unseen {
            let _ = self.windowless_start.compare_exchange(
                0,
                NEXT_WINDOWLESS_START.fetch_add(1, Ordering::SeqCst),
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            // Shown since `unseen` was read: `mark_shown` may have cleared the mark already.
            if self.presented.load(Ordering::SeqCst) {
                self.windowless_start.store(0, Ordering::SeqCst);
            }
            if !launched {
                self.launched_before_open.store(true, Ordering::SeqCst);
            }
        }
        self.ensure_app_launch_dispatched()
    }

    /// Frees a worker for this session's open when it needs one and none is free: ends
    /// launcher-started sessions never shown, unleased first and then the oldest start, until a
    /// worker comes back or 2 s in all pass. Runs before the open takes its admission permit or
    /// presentation lock, since it waits; with no such session the open fails as before. Never
    /// ends this session or `caller`, the lxapp whose Logic asked for the open.
    pub(crate) fn make_room_for_logic(&self, caller: Option<Arc<LxApp>>) {
        if self.executor.has_worker_for(self) {
            return;
        }
        let Some(manager) = get_lxapps_manager() else {
            return;
        };
        let deadline = Instant::now() + PREEMPT_BUDGET;
        for victim in manager.windowless_sessions() {
            if victim.appid == self.appid
                || caller
                    .as_ref()
                    .is_some_and(|caller| Arc::ptr_eq(caller, &victim))
            {
                continue;
            }
            let Some(completion) = manager.retire_windowless(&victim) else {
                continue;
            };
            info!("Ended windowless Logic for a user open").with_appid(victim.appid.clone());
            let left = deadline.saturating_duration_since(Instant::now());
            if completion.wait_blocking(left) && self.executor.has_worker_for(self) {
                return;
            }
            if Instant::now() >= deadline {
                return;
            }
        }
    }
}

/// How many launcher-started sessions may hold a worker at once; a user always keeps one.
fn windowless_cap() -> usize {
    get_num_workers().saturating_sub(1).max(1)
}

impl LxApps {
    /// Launcher-started sessions never shown, running Logic, in the order they give way:
    /// unleased first, then by when they were started.
    pub(crate) fn windowless_sessions(&self) -> Vec<Arc<LxApp>> {
        let apps: Vec<Arc<LxApp>> = self
            .lxapps
            .iter()
            .map(|entry| entry.value().clone())
            .collect();
        let mut windowless: Vec<Arc<LxApp>> = apps
            .into_iter()
            .filter(|app| self.is_windowless(app))
            .collect();
        windowless.sort_by_key(|app| (app.leased(), app.windowless_start.load(Ordering::SeqCst)));
        windowless
    }

    fn is_windowless(&self, app: &Arc<LxApp>) -> bool {
        let on_stack = self
            .lxapp_stack
            .lock()
            .is_ok_and(|stack| stack.contains(&app.appid));
        app.launcher_owned()
            && app.status() == LxAppSessionStatus::Closed
            && app.logic_is(app.logic_context.load(Ordering::SeqCst))
            && !on_stack
            && self
                .lxapps
                .get(&app.appid)
                .is_some_and(|live| Arc::ptr_eq(live.value(), app))
    }

    /// Retires a launcher-started session never shown, with no hide; `None` when, under its
    /// transition and presentation locks, it no longer is one (an open got there first).
    pub(crate) fn retire_windowless(&self, app: &Arc<LxApp>) -> Option<WorkerTermination> {
        self.retire_windowless_if(app, || self.is_windowless(app))
    }

    /// [`Self::retire_windowless`] for its idle timer and low memory's first pass: only while
    /// nothing leases it.
    pub(crate) fn retire_idle_windowless(&self, app: &Arc<LxApp>) -> Option<WorkerTermination> {
        self.retire_windowless_if(app, || self.is_windowless(app) && !app.leased())
    }

    fn retire_windowless_if(
        &self,
        app: &Arc<LxApp>,
        still: impl FnOnce() -> bool,
    ) -> Option<WorkerTermination> {
        self.with_session_transition(&app.appid, || {
            self.retire_locked_with_completion_if(app, true, still)
        })
        .ok()
        .flatten()
    }

    /// Low memory: ends an unleased launcher-started session never shown, then evicts as
    /// before; a leased launcher-started one goes only when neither found anything.
    pub(crate) fn evict_for_low_memory(&self) {
        let windowless = self.windowless_sessions();
        let freed = windowless
            .iter()
            .any(|app| self.retire_idle_windowless(app).is_some());
        let stack_evictable = self.lxapp_stack.lock().is_ok_and(|stack| {
            stack
                .iter()
                .any(|appid| self.lxapps.get(appid).is_some_and(|app| !app.is_home_lxapp))
        });
        self.evict_lru_lxapp();
        if freed || stack_evictable {
            return;
        }
        for app in &windowless {
            if self.retire_windowless(app).is_some() {
                info!("Evicted leased windowless Logic").with_appid(app.appid.clone());
                return;
            }
        }
    }

    /// Ends a session a failed launch left behind: launcher-started, closed and unleased.
    async fn end_failed_launch(&self, app: &Arc<LxApp>) {
        let ended = self.retire_windowless_if(app, || {
            app.launcher_owned()
                && app.status() == LxAppSessionStatus::Closed
                && !app.leased()
                && self
                    .lxapps
                    .get(&app.appid)
                    .is_some_and(|live| Arc::ptr_eq(live.value(), app))
        });
        if let Some(completion) = ended {
            // The worker is free again before the launch reports its failure.
            let _ = tokio::time::timeout(PREEMPT_BUDGET, completion.wait()).await;
        }
    }

    /// Starts `appid`'s Logic with no page (ensure, worker, `App.onLaunch`) and waits up to
    /// `deadline` for onLaunch to settle. Refuses home and control-class sessions; never-shown
    /// sessions share a cap and never end another session for a worker.
    pub(crate) async fn launch_logic(
        &self,
        appid: &str,
        deadline: Duration,
    ) -> Result<LogicLease, lingxia_error::Error> {
        let refused = || {
            lingxia_error::Error::permission_denied(format!(
                "{appid} is a host control session; its Logic cannot be launched for a lease"
            ))
        };
        if lingxia_host_config::home_app_id() == Some(appid) {
            return Err(refused());
        }
        let lease = {
            let _admission = self.admission.enter(appid)?;
            self.with_session_transition(appid, || {
                if self.session_class_for(appid) != AppSessionClass::StandardApp {
                    return Err(refused());
                }
                let live = self.lxapps.get(appid).map(|app| app.value().clone());
                if let Some(app) = live.as_ref() {
                    let context = app.logic_context.load(Ordering::SeqCst);
                    // Logic something else runs: a lease on it, and nothing else changes.
                    if app.logic_is(context) {
                        return Ok(LogicLease::bind(&Arc::downgrade(app), context));
                    }
                    if app.status() != LxAppSessionStatus::Closed
                        || app.presented.load(Ordering::SeqCst)
                    {
                        return Err(lingxia_error::Error::invalid_state(format!(
                            "{appid} is open or was shown, and its Logic is not running; open it instead"
                        )));
                    }
                }
                if self.windowless_sessions().len() >= windowless_cap() {
                    return Err(lingxia_error::Error::new(
                        lingxia_error::code::QUOTA,
                        "too many lxapps run Logic without a page",
                    ));
                }
                let channel = live
                    .as_ref()
                    .map(|app| app.release_type())
                    .unwrap_or_else(crate::default_channel);
                let app = self.ensure_lxapp_with_session_class(
                    appid.to_string(),
                    channel,
                    AppSessionClass::StandardApp,
                )?;
                let started = if app.is_home_lxapp
                    || app.app_session_class() != AppSessionClass::StandardApp
                {
                    Err(refused())
                } else if !app.logic_enabled() {
                    Err(lingxia_error::Error::not_supported(format!(
                        "{appid} has no Logic"
                    )))
                } else {
                    app.start_logic_without_page()
                };
                if let Err(error) = started {
                    // A session this launch made is not left in the map without Logic.
                    if live.as_ref().is_none_or(|live| !Arc::ptr_eq(live, &app)) {
                        self.destroy_lxapp_with_options(appid, true);
                    }
                    return Err(error);
                }
                let context = app.logic_context.load(Ordering::SeqCst);
                Ok(LogicLease::bind(&Arc::downgrade(&app), context))
            })?
        };
        let Some(app) = lease.app.upgrade() else {
            return Err(lingxia_error::Error::invalid_state(format!(
                "{appid} ended while its Logic was starting"
            )));
        };
        // Neither the admission permit nor the transition lock is held while Logic starts.
        let started = async {
            tokio::select! {
                _ = app.wait_launch_settled() => {}
                // A context that failed to start never settles onLaunch.
                _ = async {
                    while lease.is_live() {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                } => {}
            }
        };
        let result = match tokio::time::timeout(deadline, started).await {
            Err(_) => Err(lingxia_error::Error::timeout(format!(
                "{appid}'s App.onLaunch did not settle"
            ))),
            Ok(()) if !lease.is_live() => Err(lingxia_error::Error::invalid_state(format!(
                "{appid}'s Logic ended while it was starting"
            ))),
            Ok(()) => return Ok(lease),
        };
        drop(lease);
        self.end_failed_launch(&app).await;
        result
    }
}

/// [`LxApps::launch_logic`] for the facade, which hands it to host addons alone; no other crate
/// links this symbol.
#[unsafe(export_name = "lingxia_lxapp_launch_lxapp_logic_v1")]
pub(crate) extern "Rust" fn launch_lxapp_logic(
    appid: String,
    deadline: Duration,
) -> Pin<Box<dyn Future<Output = Result<LogicLease, lingxia_error::Error>> + Send>> {
    Box::pin(async move {
        let manager = get_lxapps_manager()
            .ok_or_else(|| lingxia_error::Error::internal("LxApps manager not initialized"))?;
        manager.launch_logic(&appid, deadline).await
    })
}
