//! The address bar's action slot: up to three buttons the web UI puts beside the active main
//! tab's address. Chrome shows each as a button, a page-menu item and a key shortcut, all of
//! which only report the press; the web UI answers by sending the actions again.

use lingxia_platform::traits::prelude::*;
use lxapp::LxApp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::broadcast;

pub const MAX_ADDRESS_ACTIONS: usize = 3;
const MAX_ID_LEN: usize = 32;
const MAX_LABEL_LEN: usize = 64;
const MAX_ICON_BYTES: usize = 64 * 1024;
const ICON_DIR: &str = "address-actions";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ActionInput {
    id: String,
    /// An SVG in the lxapp, drawn as a 16 pt template the chrome tints.
    icon: String,
    #[serde(default)]
    selected_icon: Option<String>,
    /// Already in the user's language.
    label: String,
    #[serde(default)]
    selected: bool,
    /// One letter: Cmd or Ctrl plus it presses the action.
    #[serde(default)]
    key: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetActionsInput {
    tab_id: String,
    url: String,
    actions: Vec<ActionInput>,
}

/// One action as chrome draws it, its icon already chosen for its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressBarAction {
    pub id: String,
    /// Absolute path of an SVG in the host cache.
    pub icon: String,
    pub label: String,
    pub selected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<char>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ActionPress {
    tab_id: String,
    id: String,
    url: String,
    title: String,
}

#[derive(Debug, Clone)]
struct Stored {
    id: String,
    icon: String,
    selected_icon: Option<String>,
    label: String,
    selected: bool,
    key: Option<char>,
}

/// The actions a tab was given, and the address they describe.
#[derive(Debug, Clone)]
struct TabActions {
    url: String,
    actions: Vec<Stored>,
}

/// Every tab's actions, all from one web UI session; another session finds none.
#[derive(Debug, Default)]
struct Slots {
    session: Option<u64>,
    tabs: HashMap<String, TabActions>,
}

/// What chrome knows of a tab when it draws its address bar.
struct TabView<'a> {
    url: Option<&'a str>,
    at_start: bool,
}

fn slots() -> &'static Mutex<Slots> {
    static SLOTS: OnceLock<Mutex<Slots>> = OnceLock::new();
    SLOTS.get_or_init(|| Mutex::new(Slots::default()))
}

fn lock_slots() -> std::sync::MutexGuard<'static, Slots> {
    slots().lock().unwrap_or_else(|e| e.into_inner())
}

fn presses() -> &'static broadcast::Sender<ActionPress> {
    static TX: OnceLock<broadcast::Sender<ActionPress>> = OnceLock::new();
    TX.get_or_init(|| broadcast::channel(16).0)
}

fn change_listener() -> &'static OnceLock<Box<dyn Fn() + Send + Sync>> {
    static LISTENER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    &LISTENER
}

/// Installed once by the host whose chrome draws the slot.
pub fn set_address_actions_change_listener(listener: Box<dyn Fn() + Send + Sync>) {
    let _ = change_listener().set(listener);
}

fn notify_changed() {
    if let Some(listener) = change_listener().get() {
        listener();
    }
}

fn is_web_url(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn valid_id(id: &str) -> bool {
    (1..=MAX_ID_LEN).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Checks the shape and copies each icon into the host cache through `cache_icon`.
fn validate(
    actions: Vec<ActionInput>,
    mut cache_icon: impl FnMut(&str) -> lingxia_error::Result<String>,
) -> lingxia_error::Result<Vec<Stored>> {
    let invalid = lingxia_error::Error::invalid_arg;
    if actions.len() > MAX_ADDRESS_ACTIONS {
        return Err(invalid(format!(
            "the address bar holds at most {MAX_ADDRESS_ACTIONS} actions"
        )));
    }
    let mut stored: Vec<Stored> = Vec::with_capacity(actions.len());
    for action in actions {
        if !valid_id(&action.id) {
            return Err(invalid(format!(
                "action id {:?} must be 1 to {MAX_ID_LEN} of a-z, 0-9 and -",
                action.id
            )));
        }
        if stored.iter().any(|other| other.id == action.id) {
            return Err(invalid(format!("action id {:?} is used twice", action.id)));
        }
        let length = action.label.chars().count();
        if action.label.trim().is_empty() || length > MAX_LABEL_LEN {
            return Err(invalid(format!(
                "action {:?} needs a label of 1 to {MAX_LABEL_LEN} characters",
                action.id
            )));
        }
        let key = match action.key.as_deref() {
            None => None,
            Some(key) => {
                let mut chars = key.chars();
                match (chars.next(), chars.next()) {
                    (Some(letter), None) if letter.is_ascii_alphabetic() => {
                        Some(letter.to_ascii_lowercase())
                    }
                    _ => {
                        return Err(invalid(format!(
                            "action {:?}'s key must be one letter",
                            action.id
                        )));
                    }
                }
            }
        };
        if key.is_some() && stored.iter().any(|other| other.key == key) {
            return Err(invalid(format!(
                "action {:?}'s key is another action's",
                action.id
            )));
        }
        let icon = cache_icon(&action.icon)?;
        let selected_icon = action
            .selected_icon
            .as_deref()
            .map(&mut cache_icon)
            .transpose()?;
        stored.push(Stored {
            id: action.id,
            icon,
            selected_icon,
            label: action.label,
            selected: action.selected,
            key,
        });
    }
    Ok(stored)
}

impl Slots {
    /// A session other than the one that set the actions sees none, and drops them.
    fn current(&mut self, session: Option<u64>) -> &mut HashMap<String, TabActions> {
        if self.session != session {
            self.tabs.clear();
            self.session = session;
        }
        &mut self.tabs
    }

    /// Stores `actions` for `tab_id` unless the tab moved on from `url`; whether it stored.
    fn set(
        &mut self,
        session: u64,
        tab_id: &str,
        url: &str,
        tab_url: Option<&str>,
        actions: Vec<Stored>,
    ) -> bool {
        if tab_url != Some(url) {
            return false;
        }
        let tabs = self.current(Some(session));
        if actions.is_empty() {
            tabs.remove(tab_id);
        } else {
            tabs.insert(
                tab_id.to_string(),
                TabActions {
                    url: url.to_string(),
                    actions,
                },
            );
        }
        true
    }

    /// What chrome draws for `tab_id`: nothing on a start or a non-web page; unselected while
    /// the tab shows another address than the one its actions describe.
    fn shown(
        &mut self,
        session: Option<u64>,
        tab_id: &str,
        tab: &TabView<'_>,
    ) -> Vec<AddressBarAction> {
        let Some(url) = tab.url.filter(|url| !tab.at_start && is_web_url(url)) else {
            return Vec::new();
        };
        let Some(slot) = self.current(session).get(tab_id) else {
            return Vec::new();
        };
        let current = slot.url == url;
        slot.actions
            .iter()
            .map(|action| {
                let selected = current && action.selected;
                let icon = match (&action.selected_icon, selected) {
                    (Some(icon), true) => icon.clone(),
                    _ => action.icon.clone(),
                };
                AddressBarAction {
                    id: action.id.clone(),
                    icon,
                    label: action.label.clone(),
                    selected,
                    key: action.key,
                }
            })
            .collect()
    }
}

fn web_ui_session() -> Option<u64> {
    lxapp::try_get(lingxia_browser::BUILTIN_BROWSER_APPID).map(|app| app.session_id())
}

fn tab_info(tab_id: &str) -> Option<lingxia_browser::BrowserTabInfo> {
    lingxia_browser::tabs()
        .into_iter()
        .find(|tab| tab.tab_id == tab_id)
}

/// The actions chrome draws in `tab_id`'s address bar while it shows `url`.
pub fn address_bar_actions(tab_id: &str, url: &str) -> Vec<AddressBarAction> {
    let Some(tab) = tab_info(tab_id) else {
        return Vec::new();
    };
    let view = TabView {
        url: Some(url),
        at_start: tab.at_start,
    };
    lock_slots().shown(web_ui_session(), tab_id, &view)
}

/// [`address_bar_actions`] as JSON, for chrome across an FFI boundary.
pub fn address_bar_actions_json(tab_id: &str, url: &str) -> String {
    serde_json::to_string(&address_bar_actions(tab_id, url)).unwrap_or_else(|_| "[]".to_string())
}

/// The user pressed action `id` in `tab_id`'s chrome while it showed `url`; false when the
/// tab does not show that action.
pub fn press_address_bar_action(tab_id: &str, id: &str, url: &str) -> bool {
    if !address_bar_actions(tab_id, url)
        .iter()
        .any(|action| action.id == id)
    {
        return false;
    }
    let title = tab_info(tab_id)
        .and_then(|tab| tab.title)
        .unwrap_or_default();
    let _ = presses().send(ActionPress {
        tab_id: tab_id.to_string(),
        id: id.to_string(),
        url: url.to_string(),
        title: title.trim().to_string(),
    });
    true
}

/// Copies an lxapp SVG into the host cache under a name its bytes pick, so chrome can draw it
/// after the web UI's session is gone.
fn cache_icon(app: &LxApp, icon: &str) -> lingxia_error::Result<String> {
    let unreadable =
        |why: String| lingxia_error::Error::invalid_arg(format!("icon {icon:?} {why}"));
    let source = app
        .resolve_accessible_path(icon)
        .map_err(|error| unreadable(error.to_string()))?;
    let bytes = std::fs::read(&source).map_err(|error| unreadable(error.to_string()))?;
    if bytes.len() > MAX_ICON_BYTES || !looks_like_svg(&bytes) {
        return Err(unreadable(format!(
            "is not an SVG of at most {} KiB",
            MAX_ICON_BYTES / 1024
        )));
    }
    let runtime =
        lxapp::get_platform().ok_or_else(|| lingxia_error::Error::internal("no host runtime"))?;
    let dir: PathBuf = runtime.app_cache_dir().join(ICON_DIR);
    let target = dir.join(format!("{:016x}.svg", fnv1a(&bytes)));
    if !target.exists() {
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&target, &bytes))
            .map_err(|error| lingxia_error::Error::io(error.to_string()))?;
    }
    Ok(target.to_string_lossy().into_owned())
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    String::from_utf8_lossy(head)
        .to_ascii_lowercase()
        .contains("<svg")
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `setActions` against the active main tab `active` (`id`, current address).
fn apply_set(
    slots: &mut Slots,
    session: u64,
    input: SetActionsInput,
    active: Option<(&str, Option<&str>)>,
    cache_icon: impl FnMut(&str) -> lingxia_error::Result<String>,
) -> lingxia_error::Result<bool> {
    crate::tabs::require_active(&input.tab_id, active.map(|(id, _)| id))?;
    let actions = validate(input.actions, cache_icon)?;
    let tab_url = active.and_then(|(_, url)| url);
    Ok(slots.set(session, &input.tab_id, &input.url, tab_url, actions))
}

#[lingxia::framework_native(
    "addressBar.setActions",
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn set_actions_route(app: Arc<LxApp>, input: SetActionsInput) -> lingxia_error::Result<()> {
    let active = crate::tabs::current_main_tab();
    let active = active
        .as_ref()
        .map(|tab| (tab.tab_id.as_str(), tab.current_url.as_deref()));
    let stored = apply_set(&mut lock_slots(), app.session_id(), input, active, |icon| {
        cache_icon(&app, icon)
    })?;
    if stored {
        notify_changed();
    }
    Ok(())
}

#[lingxia::framework_native(
    "addressBar.watchActionPresses",
    watch,
    audience = "control-surface-only",
    app = "app.lingxia.browser"
)]
fn watch_action_presses_route(
    _app: Arc<LxApp>,
) -> lingxia_error::Result<impl futures::Stream<Item = ActionPress> + Send + 'static> {
    use tokio::sync::broadcast::error::RecvError;
    Ok(futures::stream::unfold(
        presses().subscribe(),
        |mut presses| async move {
            loop {
                match presses.recv().await {
                    Ok(press) => return Some((press, presses)),
                    // A press missed while the web UI was busy is gone; the next one counts.
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                }
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(id: &str) -> ActionInput {
        ActionInput {
            id: id.to_string(),
            icon: format!("public/{id}.svg"),
            selected_icon: Some(format!("public/{id}-on.svg")),
            label: format!("Label {id}"),
            selected: true,
            key: None,
        }
    }

    fn cached(icon: &str) -> lingxia_error::Result<String> {
        Ok(format!("/cache/{icon}"))
    }

    fn page(url: &str) -> TabView<'_> {
        TabView {
            url: Some(url),
            at_start: false,
        }
    }

    const PAGE: &str = "https://example.com/a";

    #[test]
    fn a_fourth_action_or_a_bad_shape_is_refused() {
        let four = vec![action("a"), action("b"), action("c"), action("d")];
        let error = validate(four, cached).unwrap_err();
        assert!(error.is(lingxia_error::code::INVALID_ARG), "{error}");
        let refused = |edit: fn(&mut ActionInput)| {
            let mut one = action("a");
            edit(&mut one);
            validate(vec![one], cached).unwrap_err()
        };
        for error in [
            refused(|a| a.id = "Bookmark".into()),
            refused(|a| a.id = String::new()),
            refused(|a| a.id = "a".repeat(33)),
            refused(|a| a.label = "  ".into()),
            refused(|a| a.label = "x".repeat(65)),
            refused(|a| a.key = Some("dd".into())),
            refused(|a| a.key = Some("1".into())),
        ] {
            assert!(error.is(lingxia_error::code::INVALID_ARG), "{error}");
        }
        let twice = validate(vec![action("a"), action("a")], cached).unwrap_err();
        assert!(twice.is(lingxia_error::code::INVALID_ARG));
        let unreadable = validate(vec![action("a")], |_| {
            Err(lingxia_error::Error::invalid_arg("unreadable"))
        })
        .unwrap_err();
        assert!(unreadable.is(lingxia_error::code::INVALID_ARG));
        let mut keyed = action("a");
        keyed.key = Some("D".into());
        assert_eq!(validate(vec![keyed], cached).unwrap()[0].key, Some('d'));
    }

    #[test]
    fn only_the_active_main_tab_takes_actions() {
        let input = |tab: &str| SetActionsInput {
            tab_id: tab.to_string(),
            url: PAGE.to_string(),
            actions: vec![action("a")],
        };
        let mut slots = Slots::default();
        for active in [Some(("tab-2", Some(PAGE))), None] {
            let error = apply_set(&mut slots, 1, input("tab-1"), active, cached).unwrap_err();
            assert!(error.is(lingxia_error::code::NOT_FOUND));
            assert_eq!(error.reason(), Some("staleTarget"));
        }
        let stale = apply_set(
            &mut slots,
            1,
            input("tab-1"),
            Some(("tab-1", Some("https://example.com/b"))),
            cached,
        );
        assert!(
            !stale.unwrap(),
            "an address the tab left is dropped, not refused"
        );
        assert!(
            apply_set(
                &mut slots,
                1,
                input("tab-1"),
                Some(("tab-1", Some(PAGE))),
                cached
            )
            .unwrap()
        );
        assert_eq!(slots.shown(Some(1), "tab-1", &page(PAGE)).len(), 1);
    }

    #[test]
    fn actions_for_an_address_the_tab_left_are_dropped() {
        let mut slots = Slots::default();
        let actions = validate(vec![action("a")], cached).unwrap();
        assert!(!slots.set(
            1,
            "tab-1",
            PAGE,
            Some("https://example.com/b"),
            actions.clone()
        ));
        assert!(slots.shown(Some(1), "tab-1", &page(PAGE)).is_empty());
        assert!(slots.set(1, "tab-1", PAGE, Some(PAGE), actions));
        let shown = slots.shown(Some(1), "tab-1", &page(PAGE));
        assert_eq!(shown.len(), 1);
        assert!(shown[0].selected);
        assert_eq!(shown[0].icon, "/cache/public/a-on.svg");
        assert!(slots.set(1, "tab-1", PAGE, Some(PAGE), Vec::new()));
        assert!(
            slots.shown(Some(1), "tab-1", &page(PAGE)).is_empty(),
            "no actions clear the slot"
        );
    }

    #[test]
    fn a_new_address_keeps_the_buttons_unselected_until_the_web_ui_answers() {
        let mut slots = Slots::default();
        slots.set(
            1,
            "tab-1",
            PAGE,
            Some(PAGE),
            validate(vec![action("a")], cached).unwrap(),
        );
        let moved = slots.shown(Some(1), "tab-1", &page("https://example.com/next"));
        assert_eq!(moved.len(), 1, "the button stays");
        assert!(!moved[0].selected);
        assert_eq!(moved[0].icon, "/cache/public/a.svg");
    }

    #[test]
    fn the_slot_is_hidden_on_a_start_a_non_web_page_and_after_the_session() {
        let mut slots = Slots::default();
        slots.set(
            1,
            "tab-1",
            PAGE,
            Some(PAGE),
            validate(vec![action("a")], cached).unwrap(),
        );
        let start = TabView {
            url: Some(PAGE),
            at_start: true,
        };
        assert!(slots.shown(Some(1), "tab-1", &start).is_empty());
        assert!(
            slots
                .shown(Some(1), "tab-1", &page("file:///tmp/a.html"))
                .is_empty()
        );
        assert!(
            slots.shown(Some(1), "tab-2", &page(PAGE)).is_empty(),
            "never set"
        );
        assert!(
            slots.shown(None, "tab-1", &page(PAGE)).is_empty(),
            "session ended"
        );
        assert!(
            slots.shown(Some(1), "tab-1", &page(PAGE)).is_empty(),
            "a session's end clears every tab"
        );
    }
}
