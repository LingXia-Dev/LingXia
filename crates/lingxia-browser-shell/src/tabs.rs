//! What the browser's web UI may do with the main tabs: follow the active one, take focus over
//! it, classify typed text and open web addresses. Words typed in a native address bar go to
//! an unpresented instance of the web UI's entry page, which opens their results in the tab.

use lxapp::LxApp;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// How long the entry page has to open results for handed-over words.
const SEARCH_DEADLINE: Duration = Duration::from_secs(3);

// MARK: - The active tab

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum DataMode {
    Persistent,
    Ephemeral,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ActiveTab {
    /// The active main tab; `null` when there is none.
    tab_id: Option<String>,
    at_start: bool,
    data_mode: DataMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus_token: Option<String>,
}

/// The current tab when it is a main tab: an aside or URL-callback tab can be current too.
pub(crate) fn current_main_tab() -> Option<lingxia_browser::BrowserTabInfo> {
    lingxia_browser::current_tab().filter(|tab| lingxia_browser::tab_is_main(&tab.tab_id))
}

fn active_tab() -> ActiveTab {
    let tab = current_main_tab();
    let at_start = tab.as_ref().is_some_and(|tab| tab.at_start);
    let url = tab
        .as_ref()
        .filter(|tab| !tab.at_start)
        .and_then(|tab| tab.current_url.as_deref())
        .filter(|url| is_web_url(url))
        .map(ToString::to_string);
    let title = tab
        .as_ref()
        .filter(|tab| !tab.at_start)
        .and_then(|tab| tab.title.as_deref())
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(ToString::to_string);
    let tab_id = tab.map(|tab| tab.tab_id);
    let ephemeral = tab_id
        .as_deref()
        .is_some_and(lingxia_browser::tab_is_ephemeral);
    ActiveTab {
        focus_token: tab_id
            .as_deref()
            .and_then(lingxia_browser::start_focus_token),
        tab_id,
        at_start,
        data_mode: if ephemeral {
            DataMode::Ephemeral
        } else {
            DataMode::Persistent
        },
        url,
        title,
    }
}

/// A page that outlived its tab cannot move another one.
pub(crate) fn require_active(tab_id: &str, active: Option<&str>) -> lingxia_error::Result<()> {
    if active == Some(tab_id) {
        Ok(())
    } else {
        Err(
            lingxia_error::Error::not_found(format!("tab {tab_id} is not the active tab"))
                .with_reason("staleTarget"),
        )
    }
}

/// `http` or `https` only, never classified, so a bookmarked `javascript:` URL is refused
/// rather than run.
fn web_url(url: &str) -> lingxia_error::Result<String> {
    let url = url.trim();
    if is_web_url(url) && crate::address_bar::is_valid_explicit_http_url(url) {
        Ok(url.to_string())
    } else {
        Err(lingxia_error::Error::invalid_arg(
            "only http or https URLs open in a tab",
        ))
    }
}

fn is_web_url(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

// MARK: - Typed text

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Resolved {
    Address { url: String },
    Words,
}

/// Typed text as the address bar reads it: a web address, or words. Local files and lxapp
/// pages are no destination for typed text here.
fn resolve_text(input: &str) -> lingxia_error::Result<Resolved> {
    use lingxia_browser::{BrowserAddressInputTrigger, BrowserAddressValueKind};
    let response = crate::address_bar::resolve_input_with(
        lingxia_browser::BrowserAddressInputRequest {
            raw_input: input.to_string(),
            trigger: BrowserAddressInputTrigger::Submit,
            context: Default::default(),
        },
        |_, _| false,
    );
    match (response.navigation, response.state.value_kind) {
        (Some(navigation), _) if is_web_url(&navigation.url) => Ok(Resolved::Address {
            url: navigation.url,
        }),
        (None, BrowserAddressValueKind::SearchQuery) => Ok(Resolved::Words),
        _ => Err(lingxia_error::Error::invalid_arg(
            "the input is neither a web address nor words",
        )),
    }
}

// MARK: - Words handed to the web UI

/// Makes an unpresented instance of the web UI's entry page with this page query; its page
/// instance id, or `None` when the web UI has no entry page that can take it.
pub type SearchHost = fn(BTreeMap<String, String>) -> lingxia_error::Result<Option<String>>;

static SEARCH_HOST: OnceLock<SearchHost> = OnceLock::new();

/// Installed once by the host that can open the web UI.
pub fn set_search_host(host: SearchHost) {
    let _ = SEARCH_HOST.set(host);
}

/// One handover per tab: the instance that took the words, until the tab starts loading.
struct Pending {
    seq: u64,
    instance: Option<String>,
    opened: bool,
}

fn pending() -> &'static Mutex<HashMap<String, Pending>> {
    static PENDING: OnceLock<Mutex<HashMap<String, Pending>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_pending() -> std::sync::MutexGuard<'static, HashMap<String, Pending>> {
    pending().lock().unwrap_or_else(|e| e.into_inner())
}

// Off the caller: the open that ends a handover is still answering the page it disposes.
fn dispose(instance: String) {
    std::mem::drop(std::thread::spawn(move || {
        let _ = lxapp::dispose_page_instance_by_id(&instance, lxapp::CloseReason::Programmatic);
    }));
}

/// Hands `words` to the web UI for `tab_id`; false when no web UI took them.
pub(crate) fn search_in_web_ui(words: &str, tab_id: Option<&str>) -> bool {
    let (Some(host), Some(tab_id)) = (SEARCH_HOST.get(), tab_id) else {
        return false;
    };
    hand_over(*host, words, tab_id, SEARCH_DEADLINE)
}

fn hand_over(host: SearchHost, words: &str, tab_id: &str, deadline: Duration) -> bool {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let replaced = lock_pending().insert(
        tab_id.to_string(),
        Pending {
            seq,
            instance: None,
            opened: false,
        },
    );
    if let Some(instance) = replaced.and_then(|old| old.instance) {
        dispose(instance);
    }
    let query = BTreeMap::from([
        ("search".to_string(), words.trim().to_string()),
        ("tabId".to_string(), tab_id.to_string()),
    ]);
    let made = host(query);
    let mut pending = lock_pending();
    let current = pending.get_mut(tab_id).filter(|entry| entry.seq == seq);
    match (made, current) {
        (Ok(Some(instance)), Some(entry)) if entry.opened => {
            pending.remove(tab_id);
            dispose(instance);
        }
        (Ok(Some(instance)), Some(entry)) => entry.instance = Some(instance),
        // A later handover for the tab took over while this one was made.
        (Ok(Some(instance)), None) => dispose(instance),
        (made, current) => {
            if current.is_some() {
                pending.remove(tab_id);
            }
            if let Err(error) = made {
                log::warn!("[Browser] the web UI could not take the words: {error}");
            }
            return false;
        }
    }
    drop(pending);
    let tab_id = tab_id.to_string();
    std::mem::drop(std::thread::spawn(move || {
        std::thread::sleep(deadline);
        expire(&tab_id, seq);
    }));
    true
}

/// A handover whose tab never started loading ends here.
fn expire(tab_id: &str, seq: u64) {
    let mut pending = lock_pending();
    if !pending
        .get(tab_id)
        .is_some_and(|entry| entry.seq == seq && !entry.opened)
    {
        return;
    }
    let instance = pending.remove(tab_id).and_then(|entry| entry.instance);
    drop(pending);
    log::warn!(
        "[Browser] the web UI opened nothing for typed words within {}s",
        SEARCH_DEADLINE.as_secs()
    );
    if let Some(instance) = instance {
        dispose(instance);
    }
}

/// The tab started loading: the instance that took its words is done.
fn tab_opened(tab_id: &str) {
    let mut pending = lock_pending();
    let Some(entry) = pending.get_mut(tab_id) else {
        return;
    };
    match entry.instance.take() {
        Some(instance) => {
            pending.remove(tab_id);
            drop(pending);
            dispose(instance);
        }
        None => entry.opened = true,
    }
}

// MARK: - Routes

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaimInput {
    tab_id: String,
    focus_token: String,
}

#[derive(Debug, Serialize)]
struct ClaimOutput {
    granted: bool,
}

#[derive(Debug, Deserialize)]
struct ResolveInput {
    input: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenInput {
    url: String,
    #[serde(default)]
    tab_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TabOutput {
    tab_id: String,
}

#[lingxia::framework_native(
    "tabs.watchActive",
    watch,
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn watch_active_route(
    _app: Arc<LxApp>,
) -> lingxia_error::Result<impl futures::Stream<Item = ActiveTab> + Send + 'static> {
    use futures::StreamExt;
    let changes = lingxia_browser::tabs_changes();
    let mut last: Option<ActiveTab> = None;
    Ok(crate::state_then_changes((), || Some(()), changes)
        .map(|()| active_tab())
        .filter(move |state| {
            let fresh = last.as_ref() != Some(state);
            last = Some(state.clone());
            std::future::ready(fresh)
        }))
}

#[lingxia::framework_native(
    "tabs.claimFocus",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn claim_focus_route(_app: Arc<LxApp>, input: ClaimInput) -> lingxia_error::Result<ClaimOutput> {
    Ok(ClaimOutput {
        granted: lingxia_browser::claim_start_focus(&input.tab_id, &input.focus_token),
    })
}

#[lingxia::framework_native(
    "addressBar.resolve",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn resolve_route(_app: Arc<LxApp>, input: ResolveInput) -> lingxia_error::Result<Resolved> {
    resolve_text(&input.input)
}

#[lingxia::framework_native(
    "tabs.open",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn open_route(_app: Arc<LxApp>, input: OpenInput) -> lingxia_error::Result<TabOutput> {
    let url = web_url(&input.url)?;
    let Some(tab_id) = input.tab_id else {
        let tab_id = lingxia_browser::open(&url, None)?;
        return Ok(TabOutput { tab_id });
    };
    let active = current_main_tab().map(|tab| tab.tab_id);
    require_active(&tab_id, active.as_deref())?;
    lingxia_browser::open(&url, Some(&tab_id))?;
    tab_opened(&tab_id);
    Ok(TabOutput { tab_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_a_web_address_or_words() {
        assert_eq!(
            resolve_text(" example.com ").unwrap(),
            Resolved::Address {
                url: "https://example.com".into()
            }
        );
        assert_eq!(resolve_text("rust lang").unwrap(), Resolved::Words);
        assert_eq!(resolve_text("rust").unwrap(), Resolved::Words);
        for refused in ["file:///etc/hosts", "customxyz://x", "  "] {
            let error = resolve_text(refused).unwrap_err();
            assert!(error.is(lingxia_error::code::INVALID_ARG), "{refused}");
        }
        assert_eq!(
            serde_json::to_value(Resolved::Words).unwrap(),
            serde_json::json!({ "kind": "words" })
        );
        assert_eq!(
            serde_json::to_value(resolve_text("https://a.example/x").unwrap()).unwrap(),
            serde_json::json!({ "kind": "address", "url": "https://a.example/x" })
        );
    }

    #[test]
    fn only_the_active_tab_can_be_moved() {
        assert!(require_active("tab-1", Some("tab-1")).is_ok());
        for active in [Some("tab-2"), None] {
            let error = require_active("tab-1", active).unwrap_err();
            assert!(error.is(lingxia_error::code::NOT_FOUND));
            assert_eq!(error.reason(), Some("staleTarget"));
        }
    }

    #[test]
    fn tabs_open_web_urls_only() {
        assert_eq!(
            web_url(" https://example.com/a ").unwrap(),
            "https://example.com/a"
        );
        assert!(web_url("http://example.com").is_ok());
        for url in [
            "javascript:alert(1)",
            "file:///etc/hosts",
            "data:text/html,hi",
            "example.com",
        ] {
            assert!(web_url(url).is_err(), "{url}");
        }
    }

    static QUERIES: Mutex<Vec<BTreeMap<String, String>>> = Mutex::new(Vec::new());

    fn made(query: BTreeMap<String, String>) -> lingxia_error::Result<Option<String>> {
        QUERIES.lock().unwrap().push(query);
        Ok(Some("instance-1".into()))
    }

    fn none(_: BTreeMap<String, String>) -> lingxia_error::Result<Option<String>> {
        Ok(None)
    }

    fn failed(_: BTreeMap<String, String>) -> lingxia_error::Result<Option<String>> {
        Err(lingxia_error::Error::invalid_state("closed"))
    }

    fn pending_for(tab_id: &str) -> Option<(Option<String>, bool)> {
        lock_pending()
            .get(tab_id)
            .map(|entry| (entry.instance.clone(), entry.opened))
    }

    #[test]
    fn words_reach_the_entry_page_as_its_query_and_end_when_the_tab_opens() {
        assert!(hand_over(
            made,
            " rust lang ",
            "tab-a",
            Duration::from_secs(60)
        ));
        // The tests beside this one hand over to other tabs.
        let mut handed = QUERIES.lock().unwrap().clone();
        handed.retain(|query| query["tabId"] == "tab-a");
        assert_eq!(
            handed,
            [BTreeMap::from([
                ("search".to_string(), "rust lang".to_string()),
                ("tabId".to_string(), "tab-a".to_string()),
            ])]
        );
        assert_eq!(
            pending_for("tab-a"),
            Some((Some("instance-1".into()), false))
        );
        tab_opened("tab-a");
        assert_eq!(pending_for("tab-a"), None);
    }

    #[test]
    fn without_a_web_ui_entry_page_the_words_are_refused() {
        assert!(!hand_over(
            none,
            "rust lang",
            "tab-b",
            Duration::from_secs(60)
        ));
        assert!(!hand_over(
            failed,
            "rust lang",
            "tab-b",
            Duration::from_secs(60)
        ));
        assert_eq!(pending_for("tab-b"), None);
    }

    #[test]
    fn a_handover_whose_tab_never_loads_expires() {
        assert!(hand_over(
            made,
            "rust lang",
            "tab-c",
            Duration::from_millis(10)
        ));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while pending_for("tab-c").is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(pending_for("tab-c"), None);
    }
}
