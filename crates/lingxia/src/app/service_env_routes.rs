//! `serviceEnv.*`: the host's control app and its system pages read and switch the service
//! environment. Every other lxapp is refused.

use std::sync::Arc;

use lingxia_host_config::{AppEnv, ServiceEnvSnapshot, ServiceEnvSwitch};
use lxapp::LxApp;
use serde::{Deserialize, Serialize};

/// A service environment. Its own type: the route client reads only this crate's sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ServiceEnv {
    Dev,
    Prod,
}

impl From<AppEnv> for ServiceEnv {
    fn from(env: AppEnv) -> Self {
        match env {
            AppEnv::Dev => Self::Dev,
            AppEnv::Prod => Self::Prod,
        }
    }
}

impl From<ServiceEnv> for AppEnv {
    fn from(env: ServiceEnv) -> Self {
        match env {
            ServiceEnv::Dev => Self::Dev,
            ServiceEnv::Prod => Self::Prod,
        }
    }
}

/// The service environment the app runs against now and after its next launch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceEnvState {
    /// The environment the app was built for.
    build_env: ServiceEnv,
    /// The environment this process runs; unchanged until the app restarts.
    service_env: ServiceEnv,
    /// The environment the next launch uses.
    next_launch_env: ServiceEnv,
    /// The environments it may switch to.
    available: Vec<ServiceEnv>,
    /// Whether this build may switch.
    can_switch: bool,
}

#[derive(Debug, Deserialize)]
struct SetServiceEnvInput {
    env: ServiceEnv,
}

/// What `serviceEnv.set` saved, and whether the app is exiting to apply it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceEnvSwitchResult {
    state: ServiceEnvState,
    /// The app asked the OS to close it so the next launch uses the new environment; `false`
    /// with no `exitError` when `env` was already running.
    exit_requested: bool,
    /// The environment was saved but the app could not exit: close and reopen it manually.
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_error: Option<String>,
}

#[lingxia::framework_native("serviceEnv.get", audience = "control-app-or-surface")]
fn get(_app: Arc<LxApp>) -> lingxia::Result<ServiceEnvState> {
    Ok(state(lingxia_host_config::service_env_snapshot()))
}

/// Saves `env` for the next launch and asks the app to exit; nothing changes when it is already
/// running. A dev build cannot switch.
#[lingxia::framework_native("serviceEnv.set", audience = "control-app-or-surface")]
fn set(_app: Arc<LxApp>, input: SetServiceEnvInput) -> lingxia::Result<ServiceEnvSwitchResult> {
    let snapshot = match lingxia_host_config::prepare_switch(input.env.into())
        .map_err(super::service_env_error)?
    {
        ServiceEnvSwitch::Unchanged(snapshot) => {
            return Ok(ServiceEnvSwitchResult {
                state: state(snapshot),
                exit_requested: false,
                exit_error: None,
            });
        }
        ServiceEnvSwitch::RestartRequired(snapshot) => snapshot,
    };
    let exit_error = super::exit().err().map(|err| err.to_string());
    Ok(ServiceEnvSwitchResult {
        state: state(snapshot),
        exit_requested: exit_error.is_none(),
        exit_error,
    })
}

fn state(snapshot: ServiceEnvSnapshot) -> ServiceEnvState {
    ServiceEnvState {
        can_switch: snapshot.can_toggle(),
        build_env: snapshot.build_env.into(),
        service_env: snapshot.service_env.into(),
        next_launch_env: snapshot.next_launch_env.into(),
        available: snapshot.available.into_iter().map(Into::into).collect(),
    }
}
