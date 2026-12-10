use crate::appservice::event_bus::AppBusEvent;
use crate::appservice::js_runtime::{
    PageSvcSource, ServiceMessage, WorkerAssignment, WorkerService, create_app_svc,
    lxapp_service_handler, restart_app_svc, shutdown_js_context, terminate_app_svc,
};
use crate::lifecycle::AppServiceEvent;
use crate::lifecycle::PageLifecycleEvent;
use crate::{debug, error, info};
use std::time::Duration;

use rong::{JSContext, Rong, RongJS, TaskHandle, TaskMessage, Worker};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, mpsc};
use tokio::sync::oneshot::{self, Sender};

/// LxApp Async Executor
///
/// This is the central async task executor for LxApp, managing:
/// - Tokio runtime
/// - Rong JS workers
/// - Worker assignment and lifecycle
/// - Message dispatching between different subsystems
/// - Enforces core principle: one appid corresponds to one JS runtime (worker/thread)
pub struct LxAppWorkers {
    /// Message sender for communicating with workers
    sender: mpsc::Sender<ServiceMessage>,
    /// Mapping: LxApp instance pointer -> worker assignment and lifecycle state.
    instance_assignments: Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
    /// Available worker IDs for new mini-apps (FIFO)
    free_workers: Arc<Mutex<VecDeque<usize>>>,
    /// How long a terminating Logic may take to acknowledge before its worker is quarantined.
    terminate_ack_timeout: Duration,
}

/// Whether a message can arrive after its lxapp's worker is gone without that
/// meaning something went wrong. Fan-out events and teardown are delivered
/// concurrently with the unmapping; anything that needs a live worker to make
/// progress is not on this list.
fn tolerates_missing_worker(message: &ServiceMessage) -> bool {
    matches!(
        message,
        ServiceMessage::DispatchAppBusEvent { .. }
            | ServiceMessage::CallAppSvcEvent { .. }
            | ServiceMessage::CallPageSvcEvent { .. }
            | ServiceMessage::TerminateAppSvc { .. }
            | ServiceMessage::TerminatePage { .. }
            | ServiceMessage::CallInLogic { .. }
    )
}

/// The message's lxapp closed or is closing: whatever it carried (a late page
/// creation, a page's bridge call) arrived after its worker was released.
fn app_torn_down(message: &ServiceMessage) -> bool {
    let lxapp = match message {
        ServiceMessage::CreateAppSvc { lxapp, .. }
        | ServiceMessage::TerminateAppSvc { lxapp, .. }
        | ServiceMessage::TerminatePage { lxapp, .. }
        | ServiceMessage::CallAppSvcEvent { lxapp, .. }
        | ServiceMessage::CallPageSvc { lxapp, .. }
        | ServiceMessage::CreatePage { lxapp, .. }
        | ServiceMessage::CallPageSvcEvent { lxapp, .. }
        | ServiceMessage::DispatchAppBusEvent { lxapp, .. }
        | ServiceMessage::Eval { lxapp, .. } => lxapp,
        ServiceMessage::RunInLogic { lxapp, .. } | ServiceMessage::CallInLogic { lxapp, .. } => {
            lxapp
        }
    };
    lxapp.session.is_cancelled()
        || matches!(
            lxapp.status(),
            crate::lxapp::LxAppSessionStatus::Closed | crate::lxapp::LxAppSessionStatus::Closing
        )
}

impl LxAppWorkers {
    /// Lets lifecycle tests control when the worker acknowledges queued messages.
    #[cfg(test)]
    pub(crate) fn manual_for_test(
        terminate_ack_timeout: Duration,
    ) -> (Arc<Self>, mpsc::Receiver<ServiceMessage>) {
        let (sender, receiver) = mpsc::channel();
        (
            Arc::new(Self {
                sender,
                instance_assignments: Arc::new(Mutex::new(HashMap::new())),
                free_workers: Arc::new(Mutex::new(VecDeque::from([0]))),
                terminate_ack_timeout,
            }),
            receiver,
        )
    }

    /// Start the Logic executor thread and its `num_workers` JS workers.
    ///
    /// Fails when the executor cannot start (its runtime or no JS worker
    /// could be created, e.g. the process is out of file descriptors).
    pub fn init(num_workers: usize) -> Result<Arc<Self>, lingxia_error::Error> {
        let (sender, receiver) = mpsc::channel::<ServiceMessage>();
        let receiver = Arc::new(Mutex::new(receiver));
        let instance_assignments = Arc::new(Mutex::new(HashMap::new()));
        let free_workers = Arc::new(Mutex::new(VecDeque::with_capacity(num_workers)));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        let executor_instance_assignments = instance_assignments.clone();
        let executor_free_workers = free_workers.clone();
        std::thread::Builder::new()
            .name("lxapp-executor".to_string())
            .spawn(move || {
                Self::run_executor(
                    num_workers,
                    receiver,
                    executor_instance_assignments,
                    executor_free_workers,
                    ready_tx,
                );
            })
            .map_err(|err| {
                lingxia_error::Error::internal(format!("Logic executor thread: {err}"))
            })?;

        // A dropped sender means the executor thread died before reporting.
        match ready_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(reason)) => {
                return Err(lingxia_error::Error::internal(format!(
                    "Logic executor failed to start: {reason}"
                )));
            }
            Err(_) => {
                return Err(lingxia_error::Error::internal(
                    "Logic executor exited before it was ready",
                ));
            }
        }

        Ok(Arc::new(Self {
            sender,
            instance_assignments,
            free_workers,
            terminate_ack_timeout: Duration::from_secs(3),
        }))
    }

    /// Main executor loop - runs in dedicated thread
    fn run_executor(
        num_workers: usize,
        receiver: Arc<Mutex<mpsc::Receiver<ServiceMessage>>>,
        instance_assignments: Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
        free_workers: Arc<Mutex<VecDeque<usize>>>,
        ready: mpsc::SyncSender<Result<(), String>>,
    ) {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(err) => {
                let _ = ready.send(Err(format!("executor runtime: {err}")));
                return;
            }
        };
        rt.block_on(Self::run_async_executor(
            num_workers,
            receiver,
            instance_assignments,
            free_workers,
            ready,
        ));
    }

    /// Async executor main logic
    async fn run_async_executor(
        num_workers: usize,
        receiver: Arc<Mutex<mpsc::Receiver<ServiceMessage>>>,
        instance_assignments: Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
        free_workers: Arc<Mutex<VecDeque<usize>>>,
        ready: mpsc::SyncSender<Result<(), String>>,
    ) {
        info!("Starting LxApp async executor with {} workers", num_workers);

        // Initialize the shared Rong worker pool. LxApp keeps its own dedicated
        // app->worker assignment layer on top, so we explicitly choose `shared`
        // here instead of relying on Rong placement semantics.
        let rong = match Rong::<RongJS>::builder()
            .shared()
            .workers(num_workers)
            .build()
        {
            Ok(rong) => rong,
            Err(err) => {
                let _ = ready.send(Err(format!("JS worker pool: {err}")));
                return;
            }
        };
        let workers = rong.workers();

        // Start one long-lived service loop per Rong worker.
        let worker_tasks = Self::setup_js_workers(&workers).await;
        if worker_tasks.is_empty() {
            let _ = ready.send(Err("no JS worker started".to_string()));
            let _ = rong.shutdown();
            return;
        }

        {
            let mut ids: Vec<usize> = worker_tasks.keys().copied().collect();
            ids.sort_unstable();
            *free_workers.lock().unwrap() = VecDeque::from(ids);
        }
        let _ = ready.send(Ok(()));

        // Start message dispatch loop
        Self::run_message_dispatch_loop(receiver, instance_assignments, worker_tasks).await;

        // Clean up
        let _ = rong.join().await;
        info!("LxApp async executor shutdown complete");
    }

    /// Set up individual JS worker tasks
    async fn setup_js_workers(workers: &[Worker<RongJS>]) -> HashMap<usize, TaskHandle<()>> {
        let mut worker_tasks = HashMap::with_capacity(workers.len());
        for worker in workers {
            let worker_id = worker.id();

            match worker
                .spawn(async move |runtime, mut receiver| -> rong::JSResult<()> {
                    // JSContext is not Send, so each worker maintains its own context
                    let mut current_ctx: Option<JSContext> = None;

                    while let Some(TaskMessage::Custom(cmd)) = receiver.recv().await {
                        if let Ok(service) = cmd.downcast::<WorkerService>() {
                            lxapp_service_handler(
                                worker_id,
                                runtime.clone(),
                                service.svc,
                                &mut current_ctx,
                            )
                            .await;
                        }
                    }

                    if let Some(ctx) = current_ctx.take() {
                        shutdown_js_context(&ctx).await;
                    }
                    Ok(())
                })
                .await
            {
                Ok(task) => {
                    worker_tasks.insert(worker_id, task);
                }
                Err(err) => {
                    error!("Failed to spawn JS worker {}: {}", worker_id, err);
                }
            }
        }
        worker_tasks
    }

    /// Main message dispatch loop
    async fn run_message_dispatch_loop(
        receiver: Arc<Mutex<mpsc::Receiver<ServiceMessage>>>,
        instance_assignments: Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
        worker_tasks: HashMap<usize, TaskHandle<()>>,
    ) {
        loop {
            let msg = receiver.lock().unwrap().recv();
            match msg {
                Ok(message) => {
                    Self::dispatch_message(message, &instance_assignments, &worker_tasks).await;
                }
                Err(_) => {
                    error!("Service message channel closed");
                    break;
                }
            }
        }
    }

    /// Dispatch a single message to appropriate worker
    async fn dispatch_message(
        message: ServiceMessage,
        instance_assignments: &Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
        worker_tasks: &HashMap<usize, TaskHandle<()>>,
    ) {
        let appid = match &message {
            ServiceMessage::CreateAppSvc { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::TerminateAppSvc { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::TerminatePage { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::CallAppSvcEvent { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::CallPageSvc { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::CreatePage { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::CallPageSvcEvent { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::DispatchAppBusEvent { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::Eval { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::RunInLogic { lxapp, .. } => lxapp.appid.clone(),
            ServiceMessage::CallInLogic { lxapp, .. } => lxapp.appid.clone(),
        };

        // Resolve target worker strictly from instance mapping (object identity)
        let instance_key: Option<usize> = match &message {
            ServiceMessage::CreateAppSvc { lxapp, .. }
            | ServiceMessage::TerminateAppSvc { lxapp, .. }
            | ServiceMessage::TerminatePage { lxapp, .. }
            | ServiceMessage::CallAppSvcEvent { lxapp, .. }
            | ServiceMessage::CallPageSvc { lxapp, .. }
            | ServiceMessage::CreatePage { lxapp, .. }
            | ServiceMessage::CallPageSvcEvent { lxapp, .. }
            | ServiceMessage::DispatchAppBusEvent { lxapp, .. }
            | ServiceMessage::Eval { lxapp, .. } => Some(lxapp.as_ref() as *const _ as usize),
            ServiceMessage::RunInLogic { lxapp, .. }
            | ServiceMessage::CallInLogic { lxapp, .. } => {
                Some(lxapp.as_ref() as *const _ as usize)
            }
        };

        // Logic-disabled lxapps (e.g. the built-in browser) never start a worker,
        // so they legitimately have no instance mapping — dispatching to them is a
        // no-op, not an error.
        let logic_enabled = match &message {
            ServiceMessage::CreateAppSvc { lxapp, .. }
            | ServiceMessage::TerminateAppSvc { lxapp, .. }
            | ServiceMessage::TerminatePage { lxapp, .. }
            | ServiceMessage::CallAppSvcEvent { lxapp, .. }
            | ServiceMessage::CallPageSvc { lxapp, .. }
            | ServiceMessage::CreatePage { lxapp, .. }
            | ServiceMessage::CallPageSvcEvent { lxapp, .. }
            | ServiceMessage::DispatchAppBusEvent { lxapp, .. }
            | ServiceMessage::Eval { lxapp, .. } => lxapp.logic_enabled(),
            ServiceMessage::RunInLogic { lxapp, .. }
            | ServiceMessage::CallInLogic { lxapp, .. } => lxapp.logic_enabled(),
        };

        let target_worker_id = match &message {
            ServiceMessage::TerminateAppSvc { worker_id, .. } => Some(*worker_id),
            _ => instance_key.and_then(|k| {
                instance_assignments
                    .lock()
                    .unwrap()
                    .get(&k)
                    .map(WorkerAssignment::worker_id)
            }),
        };

        if let Some(worker_id) = target_worker_id {
            if let Some(worker_task) = worker_tasks.get(&worker_id) {
                if let Err(err) = worker_task
                    .send(TaskMessage::Custom(Box::new(WorkerService {
                        svc: message,
                    })))
                    .await
                {
                    error!(
                        "Failed to send service message to worker {} for appid {}: {}",
                        worker_id, appid, err
                    );
                }
            } else {
                error!(
                    "Worker {} not found in task map for appid {}",
                    worker_id, appid
                );
            }
        } else if logic_enabled {
            // No instance mapping: the message is dropped either way, to avoid
            // misrouting it to another instance's worker. Whether that is an
            // anomaly depends on the message.
            if tolerates_missing_worker(&message) || app_torn_down(&message) {
                // Closing an lxapp unmaps its worker while a fan-out or a
                // teardown message can still be in flight — a bus event
                // reaching an app that just went away is the normal end of its
                // life, not a fault, and logging it as one made the Windows
                // "no error logs" gate fail at random.
                debug!(
                    "Dropping a message for a torn-down LxApp instance (appid: {})",
                    appid
                );
            } else {
                error!(
                    "No worker mapping for LxApp instance (appid: {}) while dispatching message",
                    appid
                );
            }
        }
        // Logic-disabled app: no worker by design — silently drop.
    }

    /// Create a new lxapp service (worker reads session id from LxApp state).
    pub fn create_app_svc(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
    ) -> Result<(), lingxia_error::Error> {
        if !lxapp.logic_enabled() {
            info!("Logic disabled in lxapp.json; skipping worker startup")
                .with_appid(lxapp.appid.clone());
            return Ok(());
        }
        if !crate::js_appservice_supported() {
            return Err(lingxia_error::Error::not_supported(
                "host was built without JS AppService runtime",
            ));
        }
        create_app_svc(
            lxapp,
            &self.sender,
            &self.instance_assignments,
            &self.free_workers,
        )
    }

    /// Whether `lxapp` can start Logic now: it needs none, already has a worker, or one is free.
    pub(crate) fn has_worker_for(&self, lxapp: &crate::lxapp::LxApp) -> bool {
        if !lxapp.logic_enabled() || !crate::js_appservice_supported() {
            return true;
        }
        let key = lxapp as *const _ as usize;
        self.instance_assignments.lock().unwrap().contains_key(&key)
            || !self.free_workers.lock().unwrap().is_empty()
    }

    /// Terminate a lxapp service for a specific instance.
    pub fn terminate_app_svc(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
    ) -> Result<super::WorkerTermination, lingxia_error::Error> {
        lxapp.cancel_all_page_bridge_work();
        terminate_app_svc(
            lxapp,
            &self.sender,
            &self.instance_assignments,
            &self.free_workers,
            self.terminate_ack_timeout,
        )
    }

    pub fn restart_app_svc(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
    ) -> Result<(), lingxia_error::Error> {
        if !lxapp.logic_enabled() {
            return Ok(());
        }
        if !crate::js_appservice_supported() {
            return Err(lingxia_error::Error::not_supported(
                "host was built without JS AppService runtime",
            ));
        }
        lxapp.cancel_all_page_bridge_work();
        restart_app_svc(lxapp, &self.sender, &self.instance_assignments)
    }

    /// Create a new page service in an existing lxapp and notify when ready
    pub fn create_page_svc_with_ack(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        path: String,
        page_instance_id: Option<String>,
        ack_tx: Sender<Result<(), String>>,
    ) -> Result<(), lingxia_error::Error> {
        if !lxapp.logic_enabled() {
            let _ = ack_tx.send(Ok(()));
            return Ok(());
        }
        if !crate::js_appservice_supported() {
            return Err(lingxia_error::Error::not_supported(
                "host was built without JS AppService runtime",
            ));
        }
        self.sender.send(ServiceMessage::CreatePage {
            lxapp,
            path,
            page_instance_id,
            ack_tx,
        })?;
        Ok(())
    }

    /// Terminate a page service by object identity.
    pub(crate) fn terminate_page_svc(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        path: String,
        page_instance_id: Option<String>,
    ) -> Result<(), lingxia_error::Error> {
        self.sender.send(ServiceMessage::TerminatePage {
            lxapp,
            path,
            page_instance_id,
        })?;
        Ok(())
    }

    /// Call an AppService event (typed)
    pub fn call_app_service_event(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        event: AppServiceEvent,
        args: Option<String>,
    ) -> Result<(), lingxia_error::Error> {
        self.sender
            .send(ServiceMessage::CallAppSvcEvent { lxapp, event, args })?;
        Ok(())
    }

    /// Call a function on a PageInstance service from native code
    pub fn call_page_service(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        path: String,
        page_instance_id: Option<String>,
        name: String,
        args: Option<String>,
    ) -> Result<(), lingxia_error::Error> {
        self.sender.send(ServiceMessage::CallPageSvc {
            lxapp,
            path,
            page_instance_id,
            source: PageSvcSource::Native { name, args },
        })?;
        Ok(())
    }

    /// Call a typed page event on a PageInstance service
    pub fn call_page_service_event(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        path: String,
        page_instance_id: Option<String>,
        event: PageLifecycleEvent,
        args: Option<String>,
    ) -> Result<(), lingxia_error::Error> {
        self.sender.send(ServiceMessage::CallPageSvcEvent {
            lxapp,
            path,
            page_instance_id,
            event,
            args,
        })?;
        Ok(())
    }

    /// Dispatch a native -> JS event through the app worker.
    pub(crate) fn dispatch_app_bus_event(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        event: AppBusEvent,
    ) -> Result<(), lingxia_error::Error> {
        self.sender
            .send(ServiceMessage::DispatchAppBusEvent { lxapp, event })?;
        Ok(())
    }

    pub async fn eval_app_service(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        script: String,
        capture_calls: bool,
    ) -> Result<String, crate::EvalError> {
        let unavailable =
            |error: String| crate::EvalError::Unavailable(lingxia_error::Error::internal(error));
        let (tx, rx) = oneshot::channel();
        self.sender
            .send(ServiceMessage::Eval {
                capture_calls,
                lxapp,
                script,
                tx,
            })
            .map_err(|error| unavailable(error.to_string()))?;
        rx.await.map_err(|error| unavailable(error.to_string()))?
    }

    pub(crate) fn run_in_logic(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        job: super::js_runtime::LogicJob,
    ) -> Result<(), lingxia_error::Error> {
        self.sender
            .send(ServiceMessage::RunInLogic { lxapp, job })?;
        Ok(())
    }

    /// Queue `task` for Logic context `context` of `lxapp`. With no worker for the instance,
    /// or another context there by then, the task is dropped unrun.
    pub(crate) fn call_in_logic(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        context: u64,
        task: super::js_runtime::logic_call::LogicTask,
    ) -> Result<(), lingxia_error::Error> {
        self.sender.send(ServiceMessage::CallInLogic {
            lxapp,
            context,
            task,
        })?;
        Ok(())
    }
}

impl crate::bridge::AppServiceBackend for LxAppWorkers {
    fn forward(
        &self,
        lxapp: Arc<crate::lxapp::LxApp>,
        path: String,
        page_instance_id: Option<String>,
        message: crate::bridge::AppServiceCommand,
    ) -> Result<(), lingxia_error::Error> {
        self.sender.send(ServiceMessage::CallPageSvc {
            lxapp,
            path,
            page_instance_id,
            source: PageSvcSource::Bridge {
                message: Box::new(message),
            },
        })?;
        Ok(())
    }
}
