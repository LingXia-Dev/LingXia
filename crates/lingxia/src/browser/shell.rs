//! Internal adapter for shell-specific browser UI behavior.

#[cfg_attr(
    not(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_env = "ohos"
    )),
    allow(dead_code)
)]
pub(crate) fn resolve_input_json(request_json: &str) -> Option<String> {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::resolve_input_json(request_json);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = request_json;
        None
    }
}

/// A phone address bar's submit, as `{action: "navigate", url}`, `{action: "search"}` (the web UI
/// took the words; the field keeps them until the results load) or `{action: "reject"}`; None
/// without the browser shell, where the host resolves addresses itself.
#[cfg_attr(not(any(target_os = "android", target_env = "ohos")), allow(dead_code))]
#[cfg(not(feature = "browser-shell"))]
pub(crate) fn submit_address(_raw: &str, _current_url: &str, _tab_id: &str) -> Option<String> {
    None
}

#[cfg_attr(not(any(target_os = "android", target_env = "ohos")), allow(dead_code))]
#[cfg(feature = "browser-shell")]
pub(crate) fn submit_address(raw: &str, current_url: &str, tab_id: &str) -> Option<String> {
    use lingxia_browser::{
        BrowserAddressAction, BrowserAddressInputContext, BrowserAddressInputRequest,
        BrowserAddressInputResponse, BrowserAddressInputTrigger,
    };
    let filled = |value: &str| (!value.is_empty()).then(|| value.to_string());
    let request = BrowserAddressInputRequest {
        raw_input: raw.to_string(),
        trigger: BrowserAddressInputTrigger::Submit,
        context: BrowserAddressInputContext {
            preferred_scheme: None,
            current_url: filled(current_url),
            tab_id: filled(tab_id),
        },
    };
    let answer = resolve_input_json(&serde_json::to_string(&request).ok()?)?;
    let response: BrowserAddressInputResponse = serde_json::from_str(&answer).ok()?;
    let reply = match (response.action, response.navigation) {
        (BrowserAddressAction::Navigate, Some(navigation)) => {
            serde_json::json!({ "action": "navigate", "url": navigation.url })
        }
        (BrowserAddressAction::Search, _) => serde_json::json!({ "action": "search" }),
        _ => serde_json::json!({ "action": "reject" }),
    };
    Some(reply.to_string())
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn should_hide_url(raw: &str) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::should_hide_url(raw);
    #[cfg(not(feature = "browser-shell"))]
    {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return true;
        }
        let lowered = trimmed.to_ascii_lowercase();
        lowered.starts_with("lx:")
            || lowered.starts_with("data:")
            || lowered.starts_with("javascript:")
            || lowered.starts_with("blob:")
            || lowered == "about:blank"
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn panel_item_for_id(panel_id: &str) -> Option<(String, String)> {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::panel_item_for_id(panel_id);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = panel_id;
        None
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn panels_config_json() -> Option<String> {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::panels_config_json();
    #[cfg(not(feature = "browser-shell"))]
    None
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn open_panel_lxapp(panel_id: &str, appid: &str, path: &str) {
    #[cfg(feature = "browser-shell")]
    lingxia_browser_shell::open_panel_lxapp(panel_id, appid, path);
    #[cfg(not(feature = "browser-shell"))]
    let _ = (panel_id, appid, path);
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmark_status(url: &str) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::is_bookmarked(url);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = url;
        false
    }
}

/// Bitmask for the chrome star/pin buttons: bit 0 = bookmarked, bit 1 =
/// pinned. One call so the buttons never decode a full snapshot per URL.
#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmark_state(url: &str) -> u32 {
    #[cfg(feature = "browser-shell")]
    {
        let normalized = lingxia_browser_shell::normalize_bookmark_url(url);
        lingxia_browser_shell::bookmarks_snapshot()
            .and_then(|snapshot| {
                snapshot
                    .entries
                    .iter()
                    .find(|entry| {
                        lingxia_browser_shell::normalize_bookmark_url(&entry.url) == normalized
                    })
                    .map(|entry| {
                        let pinned =
                            lingxia_shell::is_pinned(&lingxia_shell::ShellPinTarget::Bookmark {
                                key: entry.id.clone(),
                            })
                            .unwrap_or(false);
                        0b1 | (u32::from(pinned) << 1)
                    })
            })
            .unwrap_or(0)
    }
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = url;
        0
    }
}

/// Canonical bookmark-match key — native chrome must not reimplement it.
#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn normalize_bookmark_url(raw: &str) -> String {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::normalize_bookmark_url(raw);
    // Identity fallback: without the shell there is no store to match against.
    #[cfg(not(feature = "browser-shell"))]
    raw.to_string()
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmark_remove_by_url(url: &str) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::remove_bookmark_by_url(url);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = url;
        false
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmark_pin(url: &str, title: &str) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::pin_bookmark_url(url, title);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = (url, title);
        false
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmarks_command_json(json: &str) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::bookmarks_command_json(json);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = json;
        false
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmarks_snapshot_json() -> String {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::bookmarks_snapshot_json().unwrap_or_default();
    #[cfg(not(feature = "browser-shell"))]
    String::new()
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmark_favicon_path(url: &str) -> String {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::bookmark_favicon_path(url).unwrap_or_default();
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = url;
        String::new()
    }
}

#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn store_favicon(url: &str, bytes: &[u8]) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::store_bookmark_favicon(url, bytes);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = (url, bytes);
        false
    }
}

/// FFI-flattened toggle: `false` means either "now unbookmarked" or "store
/// unavailable" — callers cannot distinguish the two.
#[cfg_attr(not(any(target_os = "ios", target_os = "macos")), allow(dead_code))]
pub(crate) fn bookmark_toggle(url: &str, title: &str) -> bool {
    #[cfg(feature = "browser-shell")]
    return lingxia_browser_shell::toggle_bookmark(url, title).unwrap_or(false);
    #[cfg(not(feature = "browser-shell"))]
    {
        let _ = (url, title);
        false
    }
}

#[cfg(feature = "browser-shell")]
pub(crate) fn register_runtime() {
    lingxia_browser_shell::register_runtime();
    lingxia_browser_shell::set_search_host(super::runtime::create_search_page);
}

#[cfg(feature = "browser-shell")]
pub(crate) fn register_route_inventory() {
    lingxia_browser_shell::register_route_inventory();
}

#[cfg(feature = "browser-shell")]
pub(crate) fn register_bundled_assets() {
    lingxia_browser_shell::register_bundled_assets();
}

#[cfg(feature = "browser-shell")]
pub(crate) fn warmup() {
    lingxia_browser_shell::warmup();
}
