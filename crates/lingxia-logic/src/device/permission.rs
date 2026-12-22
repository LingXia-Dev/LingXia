//! `lx.device.permission.get(name)` and `lx.device.permission.request(name)`.

use crate::authorization::{self, AttentionScope, LogicRoute};
use crate::i18n::{js_error, js_invalid_parameter_error};
use lingxia_error::Error;
use lingxia_platform::traits::permissions::{PermissionKind, PermissionState, Permissions};
use lxapp::LxApp;
use rong::{HostError, JSContext, JSObject, JSResult};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

const NAMES: [&str; 4] = ["location", "camera", "photos", "notifications"];

fn checked(name: &str) -> JSResult<&str> {
    if NAMES.contains(&name) {
        Ok(name)
    } else {
        Err(js_invalid_parameter_error(format!(
            "unknown permission '{name}' (expected location, camera, photos or notifications)"
        )))
    }
}

fn feature_key(name: &str) -> &'static str {
    match name {
        "location" => "device.permission.location",
        "camera" => "device.permission.camera",
        "photos" => "device.permission.photos",
        _ => "host.notification",
    }
}

/// `checked` admits only the three device names besides notifications.
fn kind(name: &str) -> PermissionKind {
    PermissionKind::parse(name).expect("a checked device permission name")
}

/// A prompt the person left unanswered leaves the permission where it was: `'prompt'`.
pub(crate) fn unanswered_is_default(
    answer: Result<PermissionState, Error>,
) -> Result<PermissionState, Error> {
    match answer {
        Err(error) if lingxia_platform::error::is_user_dismissed(&error) => {
            Ok(PermissionState::NotAsked)
        }
        answer => answer,
    }
}

fn require_feature(ctx: &JSContext, member: &str, name: &str) -> JSResult<()> {
    let key = feature_key(name);
    if crate::capability::exposes(ctx, key) {
        return Ok(());
    }
    Err(HostError::new(
        rong::error::E_NOT_SUPPORTED,
        format!("{member}('{name}') is not supported on this host"),
    )
    .into())
}

/// One OS prompt per `(guest, launch, permission)`, and only while that guest is open.
mod guest_prompt {
    use super::*;

    fn prompted() -> &'static Mutex<HashSet<(String, u64, String)>> {
        static PROMPTED: std::sync::OnceLock<Mutex<HashSet<(String, u64, String)>>> =
            std::sync::OnceLock::new();
        PROMPTED.get_or_init(|| Mutex::new(HashSet::new()))
    }

    pub(super) fn claim(app: &Arc<LxApp>, route: &str, name: &str) -> JSResult<()> {
        if lxapp::open_region(&app.appid).is_none() {
            return Err(HostError::new(
                rong::error::E_PERMISSION_DENIED,
                format!(
                    "{route}('{name}'): a guest lxapp may ask for permission only while it is open"
                ),
            )
            .into());
        }
        let first = prompted()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert((app.appid.clone(), app.session_id(), name.to_string()));
        if !first {
            return Err(HostError::new(
                rong::error::E_PERMISSION_DENIED,
                format!("{route}('{name}'): this lxapp already asked for '{name}' permission in this launch"),
            )
            .into());
        }
        Ok(())
    }
}

/// Read a permission's state without prompting, to decide before showing a
/// button that would prompt.
///
/// @example
/// ```ts
/// if (await lx.device.permission.get('notifications') === 'prompt') showEnableButton();
/// ```
/// @supports device.permission.location
/// @supports device.permission.camera
/// @supports device.permission.photos
/// @supports host.notification
/// @throws {E_INVALID_ARG} A name outside `PermissionName`.
/// @throws {E_NOT_SUPPORTED} A permission the current host does not expose.
async fn permission(ctx: JSContext, name: String) -> JSResult<String> {
    match checked(&name)? {
        "notifications" => crate::app::notification_permission(ctx).await,
        other => {
            let invocation = authorization::require(&ctx, LogicRoute::DevicePermission)?;
            require_feature(&ctx, "lx.device.permission.get", other)?;
            let runtime = invocation.lxapp().platform.clone();
            let state = runtime.permission(kind(other)).await.map_err(js_error)?;
            Ok(state.as_str().to_string())
        }
    }
}

/// Ask for a permission. Prompts where the OS has a prompt and the person has
/// not answered; otherwise resolves the current setting. Resolves `'prompt'`
/// when the system lets the person leave the prompt unanswered; where the
/// system prompt cannot be dismissed, the call waits for an answer.
///
/// @permission notifications
/// @supports device.permission.location
/// @supports device.permission.camera
/// @supports device.permission.photos
/// @supports host.notification
/// @throws {E_INVALID_ARG} A name outside `PermissionName`.
/// @throws {E_PERMISSION_DENIED} A guest lxapp asks while it is not on screen, or a second time this launch.
/// @throws {E_NOT_SUPPORTED} A permission the current host does not expose.
async fn request_permission(ctx: JSContext, name: String) -> JSResult<String> {
    match checked(&name)? {
        "notifications" => crate::app::request_notification_permission(ctx).await,
        other => {
            let invocation = authorization::require(&ctx, LogicRoute::DeviceRequestPermission)?;
            require_feature(&ctx, "lx.device.permission.request", other)?;
            let app = invocation.lxapp();
            let runtime = app.platform.clone();
            if AttentionScope::of(&invocation).owner().is_some() {
                let current = runtime.permission(kind(other)).await.map_err(js_error)?;
                if current != PermissionState::NotAsked {
                    return Ok(current.as_str().to_string());
                }
                guest_prompt::claim(&app, "lx.device.permission.request", other)?;
            }
            let state = unanswered_is_default(runtime.request_permission(kind(other)).await)
                .map_err(js_error)?;
            Ok(state.as_str().to_string())
        }
    }
}

/// Read and ask for the device permissions an lxapp needs.
fn namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::device(ctx)?, "permission")
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_property(ctx)?;
    register_api(ctx)
}

rong::js_api! {
    fn register_property(ctx) {
        namespace DeviceApi = crate::namespace::device(ctx)?;
        const permission: "PermissionApi" = namespace(ctx)?;
    }
}

rong::js_api! {
    fn register_api(ctx) {
        namespace PermissionApi = namespace(ctx)?;
        fn get(
            ts_params = "name: PermissionName",
            ts_return = "Promise<PermissionState>"
        ) = permission;
        fn request(
            ts_params = "name: PermissionName",
            ts_return = "Promise<PermissionState>"
        ) = request_permission;
    }
}
