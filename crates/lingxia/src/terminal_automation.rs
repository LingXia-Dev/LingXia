//! Native-host terminal automation facade.

use std::sync::OnceLock;

use lxapp::terminal_automation::TerminalAutomationAuthority;

struct NativeAuthoritySlot(OnceLock<TerminalAutomationAuthority>);

impl NativeAuthoritySlot {
    const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn install(&self, authority: TerminalAutomationAuthority) -> bool {
        self.0.set(authority).is_ok()
    }

    #[cfg(any(target_os = "ios", target_os = "macos"))]
    fn with<T>(&self, fallback: T, action: impl FnOnce(&TerminalAutomationAuthority) -> T) -> T {
        self.0.get().map(action).unwrap_or(fallback)
    }

    #[cfg(test)]
    fn authority(&self) -> Option<&TerminalAutomationAuthority> {
        self.0.get()
    }
}

static AUTHORITY: NativeAuthoritySlot = NativeAuthoritySlot::new();

pub(crate) fn install(authority: TerminalAutomationAuthority) -> bool {
    #[cfg(feature = "terminal-runtime")]
    lxapp::terminal_automation::install_engine(engine);
    AUTHORITY.install(authority)
}

#[cfg(feature = "terminal-runtime")]
fn engine(
    session: u64,
    action: &str,
    params: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let gone = || "the terminal pane is closed".to_string();
    let json = |error: serde_json::Error| error.to_string();
    match action {
        "write" => {
            let text = params["text"].as_str().unwrap_or_default();
            lingxia_terminal::terminal_write(session, text)
                .then_some(serde_json::Value::Null)
                .ok_or_else(gone)
        }
        "read" => {
            let scrollback = params["scrollback"] == true;
            let state =
                lingxia_terminal::terminal_read_text(session, scrollback).ok_or_else(gone)?;
            serde_json::to_value(state).map_err(json)
        }
        "commands" => {
            let blocks =
                lingxia_terminal::terminal_command_blocks_data(session).ok_or_else(gone)?;
            serde_json::to_value(blocks).map_err(json)
        }
        "output" => {
            let output =
                lingxia_terminal::terminal_command_output(session, params["line"].as_i64());
            Ok(output.unwrap_or_default().into())
        }
        other => Err(format!("unknown terminal engine action '{other}'")),
    }
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
fn with_authority<T>(fallback: T, action: impl FnOnce(&TerminalAutomationAuthority) -> T) -> T {
    AUTHORITY.with(fallback, action)
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn publish_snapshot(surface_id: &str, snapshot_json: &str) -> bool {
    with_authority(false, |authority| {
        lxapp::terminal_automation::publish_snapshot(authority, surface_id, snapshot_json).is_ok()
    })
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn remove_workspace(surface_id: &str) {
    with_authority((), |authority| {
        lxapp::terminal_automation::remove_workspace(authority, surface_id)
    });
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn take_command(surface_id: &str) -> String {
    with_authority(String::new(), |authority| {
        lxapp::terminal_automation::take_command(authority, surface_id)
    })
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn complete_command(id: u64, ok: bool, payload: &str) -> bool {
    with_authority(false, |authority| {
        lxapp::terminal_automation::complete_command(authority, id, ok, payload)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lingxia_platform::Platform;
    use std::sync::Arc;

    fn runtime(root: &std::path::Path) -> Arc<Platform> {
        Arc::new(
            Platform::new(
                root.join("data").display().to_string(),
                root.join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .expect("test platform"),
        )
    }

    #[test]
    fn native_token_installation_is_single_owner_and_expires_with_its_runtime() {
        unsafe extern "Rust" {
            #[link_name = "lingxia_lxapp_test_terminal_authority_v1"]
            fn test_terminal_authority(runtime: &Arc<Platform>) -> TerminalAutomationAuthority;
            #[link_name = "lingxia_lxapp_test_validate_terminal_authority_v1"]
            fn test_validate_terminal_authority(
                authority: &TerminalAutomationAuthority,
                runtime: Option<&Arc<Platform>>,
            ) -> Result<(), String>;
        }
        let first_root = tempfile::tempdir().expect("first runtime root");
        let successor_root = tempfile::tempdir().expect("successor runtime root");
        let first = runtime(first_root.path());
        let successor = runtime(successor_root.path());
        // SAFETY: these private workspace test harness symbols are absent from
        // lxapp's safe downstream API.
        let first_authority = unsafe { test_terminal_authority(&first) };
        let successor_authority = unsafe { test_terminal_authority(&successor) };
        let slot = NativeAuthoritySlot::new();

        assert!(slot.install(first_authority));
        assert!(!slot.install(successor_authority));
        let installed = slot.authority().expect("installed authority");
        assert!(unsafe { test_validate_terminal_authority(installed, Some(&first)) }.is_ok());
        assert!(
            unsafe { test_validate_terminal_authority(installed, Some(&successor)) }
                .expect_err("successor cannot reuse the first runtime token")
                .contains("does not match")
        );

        drop(first);
        assert!(
            unsafe { test_validate_terminal_authority(installed, None) }
                .expect_err("dropped runtime revokes its token")
                .contains("no longer live")
        );
    }
}
