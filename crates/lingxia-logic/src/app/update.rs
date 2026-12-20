use crate::authorization::{self, LogicRoute};
use crate::i18n::{
    js_error_from_business_code_with_detail, js_internal_error, js_invalid_parameter_error,
    js_resource_not_found_error,
};
use futures::channel::oneshot;
use lingxia_service::update::{
    AppUpdateApply, AppUpdateEvent, AppUpdateStage, HostAppUpdateService, UpdateError,
    UpdatePackageInfo,
};
use lxapp::LxApp;
use rong::{IntoJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, Promise};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use tokio::sync::{Mutex, watch};

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSAppUpdateEvent {
    state: String,
    stage: Option<String>,
    #[js_name = "downloadedBytes"]
    downloaded_bytes: Option<u64>,
    progress: Option<u8>,
    error: Option<String>,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSAppUpdateIteratorStep {
    done: bool,
    value: Option<JSAppUpdateEvent>,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSAppUpdateResult {
    outcome: String,
}

enum AppUpdateCompletion {
    Success(JSAppUpdateResult),
    Failed {
        stage: AppUpdateStage,
        error: String,
    },
    Canceled,
}

struct AppUpdateIteratorState {
    receiver: Option<watch::Receiver<Option<AppUpdateEvent>>>,
    terminal_seen: bool,
    iteration_closed: bool,
}

impl AppUpdateIteratorState {
    fn new(receiver: watch::Receiver<Option<AppUpdateEvent>>) -> Self {
        Self {
            receiver: Some(receiver),
            terminal_seen: false,
            iteration_closed: false,
        }
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)?;
    register_update_api(ctx)
}

fn update_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::control(ctx)?, "update")
}

rong::js_api! {
    fn register_api(ctx) {
        namespace ControlApi = crate::namespace::control(ctx)?;
        const update: "ControlUpdateApi" = update_namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_update_api(ctx) {
        namespace ControlUpdateApi = update_namespace(ctx)?;
        fn check(
            ts_params = "options?: SignalOptions",
            ts_return = "Promise<ControlUpdateInfo | null>"
        ) = check_app_update;
        fn claim(ts_return = "void") = claim_custom_update;
    }
}

/// The newer published host app version, or `null` when there is none.
///
/// A successful check does **not** take over the built-in auto-flow — that is
/// `claim()` or the result's `apply()`. Abort `signal` to stop waiting. Permission denial or a failed
/// check claims nothing. Incompatible updates are hidden as
/// `null`. Store-channel hosts still surface a newer feed version;
/// `apply()` opens the store listing instead of downloading.
///
/// @throws {E_ABORT} `signal` was aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
/// @throws {E_NETWORK} The update feed could not be fetched or read.
async fn check_app_update(
    ctx: JSContext,
    options: rong::function::Optional<crate::task_object::SignalOptions>,
) -> JSResult<JSValue> {
    let invocation = authorization::require(&ctx, LogicRoute::AppCheckUpdate)?;
    let lxapp = invocation.lxapp();
    let signal = options.0.and_then(|options| options.signal);

    let check = async {
        host_update_service_from(&lxapp)
            .check()
            .await
            .map_err(|error| match error {
                // The feed is remote; whatever stopped the check, the caller retries later.
                UpdateError::Io(detail) | UpdateError::Runtime(detail) => {
                    js_error_from_business_code_with_detail(5000, detail)
                }
                error => js_error_from_update_error(error),
            })
    };
    let update = crate::task_object::abortable(&ctx, signal, check).await?;
    let Some(update) = update else {
        return Ok(JSValue::null(&ctx));
    };
    if let Err(error) = update.ensure_runtime_compatible(lxapp::SDK_RUNTIME_VERSION, "host app") {
        log::warn!("Host app update is hidden from JS because runtime is incompatible: {error}");
        return Ok(JSValue::null(&ctx));
    }

    let store_channel = !host_update_service_from(&lxapp).self_update_supported();
    Ok(create_update_object(&ctx, update, store_channel)?.into_js_value())
}

/// Claim the process-lifetime custom host-update flow.
///
/// Irreversible: the built-in auto-flow will not prompt or download again,
/// including after the calling page unloads. Does not cancel an already-started
/// update task. Later failed checks do not undo a claim already made.
fn claim_custom_update(ctx: JSContext) -> JSResult<()> {
    authorization::require(&ctx, LogicRoute::AppClaimUpdate)?;
    lingxia_service::update::claim_custom_host_update();
    Ok(())
}

fn create_update_object(
    ctx: &JSContext,
    update: UpdatePackageInfo,
    store_channel: bool,
) -> JSResult<JSObject> {
    let obj = JSObject::new(ctx);
    obj.set("version", update.version.clone())?;
    obj.set("size", update.size)?;
    obj.set("releaseNotes", update.release_notes.clone())?;
    obj.set("via", if store_channel { "store" } else { "direct" })?;

    let package = Arc::new(StdMutex::new(Some(update)));
    obj.set(
        "apply",
        JSFunc::new(ctx, move |ctx: JSContext| {
            let invocation = authorization::require(&ctx, LogicRoute::AppApplyUpdate)?;
            lingxia_service::update::claim_custom_host_update();
            let package = package
                .lock()
                .map_err(|_| js_internal_error("app update state is poisoned"))?
                .take()
                .ok_or_else(|| js_resource_not_found_error("app update already applied"))?;
            create_apply_task(&ctx, invocation.lxapp(), package)
        })?,
    )?;

    Ok(obj)
}

fn create_apply_task(
    ctx: &JSContext,
    lxapp: Arc<LxApp>,
    package: UpdatePackageInfo,
) -> JSResult<JSObject> {
    let service = host_update_service_from(&lxapp);
    let size = package.size;
    let apply = service.apply(package);
    let (tx, rx) = watch::channel::<Option<AppUpdateEvent>>(None);
    let (completion_tx, completion_rx) = oneshot::channel::<AppUpdateCompletion>();
    spawn_app_update_forwarder(apply, tx, completion_tx);

    let final_promise =
        Promise::from_future(ctx, None, async move {
            match completion_rx.await {
                Ok(AppUpdateCompletion::Success(result)) => Ok(result),
                Ok(AppUpdateCompletion::Failed { stage, error }) => Err(js_internal_error(
                    format!("app update failed at {}: {}", stage_name(stage), error),
                )),
                Ok(AppUpdateCompletion::Canceled) | Err(_) => {
                    Err(js_internal_error("app update canceled"))
                }
            }
        })?;

    let state = Arc::new(Mutex::new(AppUpdateIteratorState::new(rx)));
    let iterator = JSObject::new(ctx);

    let next_state = state.clone();
    iterator.set(
        "next",
        JSFunc::new(ctx, move || {
            let state = next_state.clone();
            async move { app_update_next_step(&state).await }
        })?,
    )?;

    let return_state = state.clone();
    iterator.set(
        "return",
        JSFunc::new(ctx, move || {
            let state = return_state.clone();
            async move {
                let mut guard = state.lock().await;
                guard.iteration_closed = true;
                guard.receiver = None;
                Ok(JSAppUpdateIteratorStep {
                    done: true,
                    value: None,
                })
            }
        })?,
    )?;

    let downloading: crate::task_object::ProgressMap = std::rc::Rc::new(move |event| {
        if event.get::<_, String>("state").ok().as_deref() != Some("downloading") {
            return Ok(None);
        }
        let loaded = event
            .get::<_, Option<f64>>("downloadedBytes")
            .ok()
            .flatten()
            .unwrap_or(0.0);
        Ok(Some(crate::task_object::TransferProgress::bytes(
            loaded as u64,
            size,
        )))
    });
    crate::task_object::create_task(ctx, iterator, final_promise, &[], downloading, None)
}

async fn app_update_next_step(
    state: &Arc<Mutex<AppUpdateIteratorState>>,
) -> JSResult<JSAppUpdateIteratorStep> {
    let mut receiver = {
        let mut guard = state.lock().await;
        if guard.terminal_seen || guard.iteration_closed {
            return Ok(JSAppUpdateIteratorStep {
                done: true,
                value: None,
            });
        }
        guard
            .receiver
            .take()
            .ok_or_else(|| js_internal_error("app update iterator receiver unexpectedly missing"))?
    };

    let event = match receiver.changed().await {
        Ok(()) => receiver.borrow().clone(),
        Err(_) => None,
    };

    let mut guard = state.lock().await;
    if guard.iteration_closed {
        return Ok(JSAppUpdateIteratorStep {
            done: true,
            value: None,
        });
    }

    guard.receiver = Some(receiver);
    let Some(event) = event else {
        guard.terminal_seen = true;
        return Ok(JSAppUpdateIteratorStep {
            done: true,
            value: None,
        });
    };

    if is_terminal_event(&event) {
        guard.terminal_seen = true;
        guard.receiver = None;
    }

    Ok(JSAppUpdateIteratorStep {
        done: false,
        value: Some(js_event_from_update_event(event)),
    })
}

fn spawn_app_update_forwarder(
    mut apply: AppUpdateApply,
    tx: watch::Sender<Option<AppUpdateEvent>>,
    completion_tx: oneshot::Sender<AppUpdateCompletion>,
) {
    std::mem::drop(rong::RongExecutor::global().spawn(async move {
        let mut completion_tx = Some(completion_tx);
        while let Some(event) = apply.next().await {
            if matches!(event, AppUpdateEvent::Available(_)) {
                continue;
            }

            let terminal = is_terminal_event(&event);
            if terminal && let Some(sender) = completion_tx.take() {
                let _ = sender.send(completion_from_event(&event));
            }

            let _ = tx.send(Some(event));

            if terminal {
                return;
            }
        }

        if let Some(sender) = completion_tx.take() {
            let _ = sender.send(AppUpdateCompletion::Canceled);
        }
    }));
}

fn completion_from_event(event: &AppUpdateEvent) -> AppUpdateCompletion {
    match event {
        AppUpdateEvent::InstallRequested { .. } => {
            AppUpdateCompletion::Success(JSAppUpdateResult {
                outcome: "installRequested".to_string(),
            })
        }
        AppUpdateEvent::StoreOpened { .. } => AppUpdateCompletion::Success(JSAppUpdateResult {
            outcome: "storeOpened".to_string(),
        }),
        AppUpdateEvent::Failed { stage, error } => AppUpdateCompletion::Failed {
            stage: *stage,
            error: error.clone(),
        },
        _ => AppUpdateCompletion::Canceled,
    }
}

fn host_update_service_from(lxapp: &LxApp) -> HostAppUpdateService {
    HostAppUpdateService::new(lxapp.platform.clone(), lxapp::provider::update_provider())
}

fn is_terminal_event(event: &AppUpdateEvent) -> bool {
    matches!(
        event,
        AppUpdateEvent::InstallRequested { .. }
            | AppUpdateEvent::StoreOpened { .. }
            | AppUpdateEvent::Failed { .. }
    )
}

fn js_event_from_update_event(event: AppUpdateEvent) -> JSAppUpdateEvent {
    match event {
        AppUpdateEvent::DownloadStarted { .. } => JSAppUpdateEvent {
            state: "downloading".to_string(),
            stage: None,
            downloaded_bytes: None,
            progress: None,
            error: None,
        },
        AppUpdateEvent::DownloadProgress {
            downloaded_bytes,
            progress,
            ..
        } => JSAppUpdateEvent {
            state: "downloading".to_string(),
            stage: None,
            downloaded_bytes: Some(downloaded_bytes),
            progress,
            error: None,
        },
        AppUpdateEvent::Downloaded { .. } => JSAppUpdateEvent {
            state: "downloaded".to_string(),
            stage: None,
            downloaded_bytes: None,
            progress: None,
            error: None,
        },
        AppUpdateEvent::InstallRequested { .. } => JSAppUpdateEvent {
            state: "installRequested".to_string(),
            stage: None,
            downloaded_bytes: None,
            progress: None,
            error: None,
        },
        AppUpdateEvent::StoreOpened { .. } => JSAppUpdateEvent {
            state: "storeOpened".to_string(),
            stage: None,
            downloaded_bytes: None,
            progress: None,
            error: None,
        },
        AppUpdateEvent::Failed { stage, error } => JSAppUpdateEvent {
            state: "failed".to_string(),
            stage: Some(stage_name(stage).to_string()),
            downloaded_bytes: None,
            progress: None,
            error: Some(error),
        },
        AppUpdateEvent::Available(_) => unreachable!("apply task filters availability events"),
    }
}

fn stage_name(stage: AppUpdateStage) -> &'static str {
    match stage {
        AppUpdateStage::Check => "check",
        AppUpdateStage::Download => "download",
        AppUpdateStage::Install => "install",
    }
}

fn js_error_from_update_error(error: UpdateError) -> rong::RongJSError {
    match error {
        UpdateError::InvalidParameter(detail) => js_invalid_parameter_error(detail),
        UpdateError::UnsupportedOperation(detail) => {
            js_error_from_business_code_with_detail(6000, detail)
        }
        UpdateError::RequiresRuntimeUpgrade(detail) => {
            js_error_from_business_code_with_detail(6002, detail)
        }
        UpdateError::Incompatible(detail) => crate::i18n::host_error(&lingxia_error::Error::from(
            UpdateError::Incompatible(detail),
        ))
        .into(),
        UpdateError::ResourceNotFound(detail) => js_resource_not_found_error(detail),
        error @ (UpdateError::StorageFull(_) | UpdateError::NotInstalled(_)) => {
            crate::i18n::host_error(&lingxia_error::Error::from(error)).into()
        }
        UpdateError::Io(detail) | UpdateError::Runtime(detail) => js_internal_error(detail),
    }
}
