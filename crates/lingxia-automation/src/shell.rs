//! Host-shell state used to set up and assert end-to-end automation flows.

use crate::require_host_context;
use crate::resolve::json_to_js;
use lingxia_shell::{ShellError, ShellPinTarget};
use rong::{FromJSObject, HostError, JSContext, JSResult, JSValue, js_class, js_method};

#[js_class(clone)]
pub(crate) struct JSShellDriver {}

impl JSShellDriver {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[derive(FromJSObject)]
struct PinInput {
    kind: String,
    key: Option<String>,
    id: Option<String>,
    url: Option<String>,
    title: Option<String>,
}

#[derive(FromJSObject)]
struct SetPinOptions {
    kind: String,
    key: Option<String>,
    id: Option<String>,
    url: Option<String>,
    title: Option<String>,
    pinned: bool,
}

fn pin_target(
    kind: &str,
    key: Option<String>,
    id: Option<String>,
    url: Option<String>,
    title: Option<String>,
) -> JSResult<ShellPinTarget> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "lxapp" => {
            let key = key.ok_or_else(|| {
                crate::error::invalid_arg("lxapp shell Pin requires a non-empty 'key'")
            })?;
            Ok(ShellPinTarget::Lxapp { key })
        }
        "site" => {
            let id = id.ok_or_else(|| {
                crate::error::invalid_arg("site shell Pin requires a non-empty 'id'")
            })?;
            let url = url.ok_or_else(|| {
                crate::error::invalid_arg("site shell Pin requires a non-empty 'url'")
            })?;
            Ok(ShellPinTarget::Site {
                id,
                url,
                title: title.unwrap_or_default(),
            })
        }
        other => Err(crate::error::invalid_arg(format!(
            "unknown shell Pin kind '{other}' (expected lxapp | site)"
        ))),
    }
}

/// A shell failure as the framework code a test branches on.
fn shell_err(error: ShellError) -> rong::RongJSError {
    let message = error.to_string();
    match error {
        ShellError::NotInitialized => {
            crate::error::not_supported(format!("the host has no shell: {message}"))
        }
        ShellError::LimitReached { .. }
        | ShellError::ConcurrentMutation { .. }
        | ShellError::ConcurrentPinMutation
        | ShellError::StaleSidebarActionIntent { .. }
        | ShellError::SidebarActionDisabled { .. } => crate::error::invalid_state(message),
        ShellError::SidebarActionNotFound { .. } => {
            crate::error::coded(crate::error::E_NOT_FOUND, message).into()
        }
        ShellError::Io(_) => crate::error::coded(lingxia_error::code::IO, message).into(),
        ShellError::Host(_) | ShellError::UnsupportedVersion { .. } => {
            crate::error::internal(message)
        }
        _ => crate::error::invalid_arg(message),
    }
}

fn pins_to_js(ctx: &JSContext) -> JSResult<JSValue> {
    let pins = lingxia_shell::pins().map_err(shell_err)?;
    let value =
        serde_json::to_value(pins).map_err(|error| crate::error::internal(error.to_string()))?;
    json_to_js(ctx, &value)
}

#[js_class(rename = "ShellDriver")]
impl JSShellDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_ILLEGAL_CONSTRUCTOR,
            "Use lx.automation().shell",
        )
        .into())
    }

    /// Read the ordered shortcuts currently projected into the host sidebar.
    #[js_method]
    async fn pins(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        pins_to_js(&ctx)
    }

    /// Commit a complete permutation of the current mixed list.
    #[js_method(rename = "reorderPins")]
    async fn reorder_pins(&self, ctx: JSContext, items: Vec<PinInput>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let items = items
            .into_iter()
            .map(|item| {
                pin_target(&item.kind, item.key, item.id, item.url, item.title)
                    .map(lingxia_shell::ShellPin)
            })
            .collect::<JSResult<Vec<_>>>()?;
        lingxia_shell::reorder_pins(items).map_err(shell_err)?;
        pins_to_js(&ctx)
    }

    /// Idempotently set one shortcut through the real persisted shell manager.
    /// New Pins append; limit failures leave the existing order unchanged.
    /// Returning the complete order makes physical hit-testing deterministic.
    #[js_method(rename = "setPin")]
    async fn set_pin(&self, ctx: JSContext, options: SetPinOptions) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let target = pin_target(
            &options.kind,
            options.key,
            options.id,
            options.url,
            options.title,
        )?;
        lingxia_shell::set_pinned(target, options.pinned).map_err(shell_err)?;
        pins_to_js(&ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::pin_target;

    #[test]
    fn pin_kind_is_explicit_and_case_insensitive() {
        assert!(matches!(
            pin_target("LxApp", Some("chat".to_string()), None, None, None).unwrap(),
            lingxia_shell::ShellPinTarget::Lxapp { key } if key == "chat"
        ));
        assert!(pin_target("surface", Some("chat".to_string()), None, None, None).is_err());
    }
}
