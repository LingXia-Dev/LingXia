//! Mocks: the lxapp's `mocks/index.ts` handlers and the selection that
//! decides, per call, whether a handler or the real backend answers.
//!
//! ```text
//! per call:   test route  >  scenario rule  >  selection → mock handler | real
//! ```
//!
//! Rust decides, JS executes: [`Mocks::decide`] names the handler key (or
//! says no handler matches) after routes and rules passed, and the Logic
//! wrapper runs the handler. The loaded source lives here per appid; each
//! Logic context evaluates it lazily and again whenever its `generation`
//! moves (a reload, a reset, each spec of a run), which is the whole "fresh
//! state" mechanism.

use super::capture::{REDACTED, redact_url};
use super::registry::{UrlMatcher, now_ms};
use lingxia_control_protocol::mock::{
    MockConfig, MockEntry, MockMode, MockOwner, MockTarget, NATIVE_PREFIX, Selection, SourceLines,
    describe_selection, native_route_matches, parse_handler_key, parse_target,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::sync::Arc;

/// Owner of the requests a mock answer holds open (`hang`, an SSE stream
/// without `drop`); reloads and resets release them.
pub(crate) const MOCK_HOLDER: &str = "@mocks";
/// Unhandled calls and handler errors a set keeps for status.
const MAX_DIAGNOSTICS: usize = 50;

/// A call the runtime's mocks can answer.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Call<'a> {
    Http {
        method: &'a str,
        url: &'a str,
    },
    /// A native route the lxapp's Logic calls.
    Native {
        route: &'a str,
    },
}

impl Call<'_> {
    /// `GET https://h/x` (credentials redacted) or `native notes.list`.
    fn shown(&self) -> (String, String) {
        match self {
            Self::Http { method, url } => (method.to_ascii_uppercase(), redact_url(url, REDACTED)),
            Self::Native { route } => (NATIVE_PREFIX.to_string(), route.to_string()),
        }
    }
}

/// A compiled target.
#[derive(Debug, Clone)]
enum Matcher {
    Http(Option<String>, UrlMatcher),
    Native(String),
}

impl Matcher {
    fn matches(&self, call: Call<'_>) -> bool {
        match (self, call) {
            (Self::Http(expected, matcher), Call::Http { method, url }) => {
                expected
                    .as_deref()
                    .is_none_or(|expected| expected.eq_ignore_ascii_case(method))
                    && matcher.is_match(url)
            }
            (Self::Native(glob), Call::Native { route }) => native_route_matches(glob, route),
            _ => false,
        }
    }

    /// Whether this certainly matches every call `other` matches.
    fn covers(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Http(method, url), Self::Http(other_method, other_url)) => {
                (method.is_none() || method == other_method) && url.covers(other_url)
            }
            (Self::Native(glob), Self::Native(other)) => {
                glob == other
                    || glob == "**"
                    || (!other.contains('*') && native_route_matches(glob, other))
            }
            _ => false,
        }
    }
}

/// One handler key, compiled.
#[derive(Debug, Clone)]
pub(crate) struct MockKey {
    pub key: String,
    matcher: Matcher,
    pub hits: u64,
    /// An earlier key that matches every call this one does: it never answers.
    pub hidden_by: Option<String>,
}

/// Compile an HTTP (`METHOD url-glob`) or native (`native route-glob`) target.
fn compile(target: &str) -> Result<Matcher, String> {
    match parse_target(target)? {
        MockTarget::Http { method, url } => {
            let matcher = super::scenario::parse_url_string(&url)
                .map_err(|err| format!("'{target}': {err}"))?;
            Ok(Matcher::Http(method, matcher))
        }
        MockTarget::Native { route } => Ok(Matcher::Native(route)),
        MockTarget::Function { name } => Err(format!(
            "'{name}' is a Function name; the runtime selects HTTP and native targets only"
        )),
    }
}

/// A call no handler key matched, for status.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Unhandled {
    pub method: String,
    /// Credentials redacted.
    pub url: String,
    pub count: u64,
    pub last_ms: u64,
}

/// A handler that threw or returned something that is not an answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HandlerError {
    pub key: String,
    pub message: String,
    pub count: u64,
    pub last_ms: u64,
}

/// Why handler state started over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fresh {
    /// The first load of the session.
    Load,
    /// A save under `mocks/`.
    Reload,
    /// `lxdev mock reset`.
    Reset,
    /// A spec of a test run started.
    Spec,
}

impl Fresh {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Reload => "reload",
            Self::Reset => "reset",
            Self::Spec => "spec",
        }
    }
}

/// The mocks of one lxapp.
#[derive(Debug, Clone)]
pub(crate) struct MockSet {
    pub appid: String,
    /// A script whose value is the default export of `mocks/index.ts`.
    pub source: Arc<str>,
    /// The name `source` is evaluated under, one per load: a stack from an
    /// earlier load is never read with this load's `lines`.
    pub script: String,
    lines: SourceLines,
    /// A plugin playground's `mocks/grants.ts`, the same way: a mock too, so it starts over
    /// with the handlers at each `generation`.
    pub grants: Option<Arc<str>>,
    pub keys: Vec<MockKey>,
    /// `mocks/config.json`; `None` when the file is absent.
    pub config: Option<MockConfig>,
    /// The config's entries as the lowest owner.
    config_selection: Selection,
    /// Moves on every load and reset; Logic contexts re-evaluate `source`
    /// when it does.
    pub generation: u64,
    pub fresh_ms: u64,
    pub fresh: Fresh,
    pub unhandled: Vec<Unhandled>,
    pub errors: Vec<HandlerError>,
}

impl MockSet {
    fn key_index(&self, call: Call<'_>) -> Option<usize> {
        self.keys.iter().position(|key| key.matcher.matches(call))
    }
}

/// How the selection answers one call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MockDecision {
    /// The real backend answers.
    Real,
    /// The handler under this key answers.
    Mock { key: String },
    /// The selection says mock, but no key matches: the call fails.
    /// `first` when this method and URL were not seen unhandled before.
    Unhandled { detail: String, first: bool },
}

/// Every lxapp's mocks and the session-wide selection owners.
#[derive(Debug, Default)]
pub(crate) struct Mocks {
    pub sets: Vec<MockSet>,
    /// `baseline`, `dev` and run owners; each set carries its `config`.
    pub selection: Selection,
    next_generation: u64,
    /// Compiled selection targets.
    compiled: RefCell<Vec<(String, Option<Matcher>)>>,
}

impl Mocks {
    pub(crate) const fn new() -> Self {
        Self {
            sets: Vec::new(),
            selection: Selection::new(),
            next_generation: 0,
            compiled: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn set(&self, appid: &str) -> Option<&MockSet> {
        self.sets.iter().find(|set| set.appid == appid)
    }

    fn set_mut(&mut self, appid: &str) -> Option<&mut MockSet> {
        self.sets.iter_mut().find(|set| set.appid == appid)
    }

    fn bump(&mut self) -> u64 {
        self.next_generation += 1;
        self.next_generation
    }

    /// Load (or replace) an app's handlers and config. All or nothing: an
    /// invalid key or config keeps the previous set. Returns the new
    /// generation.
    pub(crate) fn load(
        &mut self,
        appid: &str,
        source: &str,
        keys: &[String],
        config: Option<&Value>,
    ) -> Result<u64, String> {
        let mut compiled = Vec::with_capacity(keys.len());
        for key in keys {
            parse_handler_key(key).map_err(|err| format!("mocks/index.ts: {err}"))?;
            let matcher = compile(key).map_err(|err| format!("mocks/index.ts: {err}"))?;
            if compiled.iter().any(|seen: &MockKey| seen.key == *key) {
                return Err(format!("mocks/index.ts: '{key}' is listed twice"));
            }
            let hidden_by = compiled
                .iter()
                .find(|seen| seen.matcher.covers(&matcher))
                .map(|seen| seen.key.clone());
            compiled.push(MockKey {
                key: key.clone(),
                matcher,
                hits: 0,
                hidden_by,
            });
        }
        let config = config
            .filter(|value| !value.is_null())
            .map(|value| MockConfig::parse(value, Some(keys)))
            .transpose()?;
        let mut config_selection = Selection::default();
        if let Some(config) = &config {
            config_selection.replace(MockOwner::Config, Selection::config_entries(config));
        }
        let generation = self.bump();
        let now = now_ms();
        // Hits count since the handler state started over, so a reload
        // starts them over with it; unhandled calls and handler errors carry
        // their own times and stay.
        let previous = self.set_mut(appid).map(|set| {
            (
                std::mem::take(&mut set.unhandled),
                std::mem::take(&mut set.errors),
            )
        });
        let fresh = if previous.is_some() {
            Fresh::Reload
        } else {
            Fresh::Load
        };
        let (unhandled, errors) = previous.unwrap_or_default();
        let set = MockSet {
            appid: appid.to_string(),
            source: Arc::from(source),
            script: format!("lx-mocks://{generation}/index.js"),
            lines: SourceLines::default(),
            grants: None,
            keys: compiled,
            config,
            config_selection,
            generation,
            fresh_ms: now,
            fresh,
            unhandled,
            errors,
        };
        self.sets.retain(|set| set.appid != appid);
        self.sets.push(set);
        Ok(generation)
    }

    /// `(key, earlier key)` of the app's handler keys that can never answer.
    pub(crate) fn hidden_keys(&self, appid: &str) -> Vec<(String, String)> {
        self.set(appid)
            .into_iter()
            .flat_map(|set| &set.keys)
            .filter_map(|key| Some((key.key.clone(), key.hidden_by.clone()?)))
            .collect()
    }

    /// Say where the lines of the app's loaded source come from.
    pub(crate) fn set_lines(&mut self, appid: &str, lines: SourceLines) {
        if let Some(set) = self.set_mut(appid) {
            set.lines = lines;
        }
    }

    /// `mocks/devices.ts:12` for a handler error's stack.
    pub(crate) fn locate(&self, appid: &str, stack: &str) -> Option<String> {
        let set = self.set(appid)?;
        set.lines.locate(stack, &set.script)
    }

    /// Give the app's loaded set its grants source (`None`: it has none).
    pub(crate) fn set_grants(&mut self, appid: &str, grants: Option<&str>) {
        if let Some(set) = self.set_mut(appid) {
            set.grants = grants.map(Arc::from);
        }
    }

    /// Drop an app's handlers and config (its `mocks/` is gone): the app
    /// then has no mocks, as if none had been loaded. Whether it had any.
    pub(crate) fn unload(&mut self, appid: &str) -> bool {
        let before = self.sets.len();
        self.sets.retain(|set| set.appid != appid);
        let removed = self.sets.len() != before;
        if removed {
            self.bump();
        }
        removed
    }

    /// Start handler state, and the hits counted since, over for `appid`,
    /// or for every app. Returns the new generation of each.
    pub(crate) fn reset(&mut self, appid: Option<&str>, why: Fresh) -> Vec<(String, u64)> {
        let now = now_ms();
        let apps: Vec<String> = self
            .sets
            .iter()
            .filter(|set| appid.is_none_or(|appid| set.appid == appid))
            .map(|set| set.appid.clone())
            .collect();
        apps.into_iter()
            .map(|appid| {
                let generation = self.bump();
                if let Some(set) = self.set_mut(&appid) {
                    set.generation = generation;
                    set.fresh_ms = now;
                    set.fresh = why;
                    for key in &mut set.keys {
                        key.hits = 0;
                    }
                }
                (appid, generation)
            })
            .collect()
    }

    /// Drop every set and every owner's selection: the dev session ended.
    pub(crate) fn clear(&mut self) {
        self.sets.clear();
        self.selection = Selection::default();
    }

    /// Whether `target` matches the call. An uncompilable target (never
    /// installed; defensive) matches nothing.
    fn target_matches(&self, target: &str, call: Call<'_>) -> bool {
        let mut compiled = self.compiled.borrow_mut();
        let position = match compiled.iter().position(|(seen, _)| seen == target) {
            Some(position) => position,
            None => {
                compiled.push((target.to_string(), compile(target).ok()));
                compiled.len() - 1
            }
        };
        compiled[position]
            .1
            .as_ref()
            .is_some_and(|matcher| matcher.matches(call))
    }

    /// The mode the selection gives this call of `appid` — the session owners first, then the
    /// app's config — the layer that decided (`default` when none did), and whether a whole
    /// value (`all`/`none`) decided rather than a target.
    fn selected(&self, appid: &str, call: Call<'_>) -> (MockMode, &'static str, bool) {
        let matches = |target: &str| self.target_matches(target, call);
        let decided = self.selection.decide(&matches).or_else(|| {
            self.set(appid)
                .and_then(|set| set.config_selection.decide(&matches))
        });
        match decided {
            Some((owner, entry)) => (
                entry.mode(),
                owner.layer(entry),
                matches!(entry, MockEntry::Whole(_)),
            ),
            None => (MockMode::None, "default", true),
        }
    }

    /// Who answers a call routes and rules passed on, and the selection
    /// layer that decided it. A selected `all` with no loaded set fails
    /// closed, including for an app not known when the dev session started.
    pub(crate) fn decide(
        &mut self,
        appid: &str,
        method: &str,
        url: &str,
    ) -> (MockDecision, Option<&'static str>) {
        self.decide_call(appid, Call::Http { method, url })
    }

    /// [`decide`](Self::decide) for any call the runtime answers.
    pub(crate) fn decide_call(
        &mut self,
        appid: &str,
        call: Call<'_>,
    ) -> (MockDecision, Option<&'static str>) {
        let (mode, layer, whole) = self.selected(appid, call);
        if mode == MockMode::None {
            return (MockDecision::Real, Some(layer));
        }
        // A whole `all` uses the native mocks that exist; a route without one stays local and
        // real. A named native target is strict, and HTTP never falls through.
        if whole
            && matches!(call, Call::Native { .. })
            && self
                .set(appid)
                .is_none_or(|set| set.key_index(call).is_none())
        {
            return (MockDecision::Real, Some(layer));
        }
        let (method, shown) = call.shown();
        let Some(set) = self.set_mut(appid) else {
            return (
                MockDecision::Unhandled {
                    detail: format!(
                        "no mock handlers loaded for {appid}; blocked {method} {shown} under mock all"
                    ),
                    first: true,
                },
                Some(layer),
            );
        };
        let decision = match set.key_index(call) {
            Some(index) => {
                let key = &mut set.keys[index];
                key.hits += 1;
                MockDecision::Mock {
                    key: key.key.clone(),
                }
            }
            None => {
                let now = now_ms();
                let mut first = false;
                match set
                    .unhandled
                    .iter_mut()
                    .find(|seen| seen.method == method && seen.url == shown)
                {
                    Some(seen) => {
                        seen.count += 1;
                        seen.last_ms = now;
                    }
                    None => {
                        first = true;
                        if set.unhandled.len() >= MAX_DIAGNOSTICS {
                            set.unhandled.remove(0);
                        }
                        set.unhandled.push(Unhandled {
                            method: method.clone(),
                            url: shown.clone(),
                            count: 1,
                            last_ms: now,
                        });
                    }
                }
                let suggested = match call {
                    Call::Http { url, .. } => format!("{method} {}", suggested_glob(url)),
                    Call::Native { route } => format!("{NATIVE_PREFIX} {route}"),
                };
                MockDecision::Unhandled {
                    detail: format!(
                        "no mock handler for {method} {shown}; add '{suggested}' to \
                         mocks/index.ts, or run: lxdev mock none '{suggested}'"
                    ),
                    first,
                }
            }
        };
        (decision, Some(layer))
    }

    /// Note a handler failure for status.
    pub(crate) fn failed(&mut self, appid: &str, key: &str, message: &str) {
        let Some(set) = self.set_mut(appid) else {
            return;
        };
        let now = now_ms();
        let message: String = message.chars().take(300).collect();
        match set.errors.iter_mut().find(|seen| seen.key == key) {
            Some(seen) => {
                seen.count += 1;
                seen.message = message;
                seen.last_ms = now;
            }
            None => {
                if set.errors.len() >= MAX_DIAGNOSTICS {
                    set.errors.remove(0);
                }
                set.errors.push(HandlerError {
                    key: key.to_string(),
                    message,
                    count: 1,
                    last_ms: now,
                });
            }
        }
    }

    /// The session baseline (`lingxia dev --mock`).
    pub(crate) fn baseline(&self) -> Option<MockMode> {
        self.selection
            .entries(&MockOwner::Baseline)
            .iter()
            .rev()
            .find_map(|entry| match entry {
                MockEntry::Whole(mode) => Some(*mode),
                MockEntry::Targets(..) => None,
            })
    }

    /// A test run's whole selection (`lxdev test --mock`), while one is set.
    fn run_mode(&self) -> Option<MockMode> {
        self.selection
            .owners()
            .into_iter()
            .find_map(|owner| match owner {
                MockOwner::Run(_) => {
                    self.selection
                        .entries(owner)
                        .iter()
                        .find_map(|entry| match entry {
                            MockEntry::Whole(mode) => Some(*mode),
                            MockEntry::Targets(..) => None,
                        })
                }
                _ => None,
            })
    }

    /// `session.network.mock.status`: per app the effective selection in
    /// one line (`selection`), which a test run also sees unless it was
    /// started with `--mock`; its handlers and their hits since the handler
    /// state started over (`fresh`), unhandled calls and handler errors; the
    /// session's baseline and live entries, and the whole value of a run
    /// started with `--mock`.
    pub(crate) fn status(&self) -> Value {
        let baseline = self.baseline();
        let live = self.selection.entries(&MockOwner::Dev);
        let run = self.run_mode();
        let apps: Vec<Value> = self
            .sets
            .iter()
            .map(|set| {
                json!({
                    "appid": set.appid,
                    "selection": match run {
                        Some(mode) => format!("{mode} — from lxdev test --mock, for the running test"),
                        None => describe_selection(set.config.as_ref(), baseline, live),
                    },
                    "config": set.config,
                    "handlers": set.keys.len(),
                    "keys": set.keys.iter().map(|key| {
                        let mut entry = json!({ "key": key.key, "hits": key.hits });
                        if let Some(first) = &key.hidden_by {
                            entry["hiddenBy"] = json!(first);
                        }
                        entry
                    }).collect::<Vec<_>>(),
                    "unhandled": set.unhandled.iter().map(|entry| json!({
                        "method": entry.method,
                        "url": entry.url,
                        "count": entry.count,
                        "last": super::scenario::iso_utc(entry.last_ms as i64),
                    })).collect::<Vec<_>>(),
                    "errors": set.errors.iter().map(|entry| json!({
                        "key": entry.key,
                        "message": entry.message,
                        "count": entry.count,
                        "last": super::scenario::iso_utc(entry.last_ms as i64),
                    })).collect::<Vec<_>>(),
                    "generation": set.generation,
                    "fresh": {
                        "reason": set.fresh.as_str(),
                        "at": super::scenario::iso_utc(set.fresh_ms as i64),
                    },
                })
            })
            .collect();
        json!({
            "apps": apps,
            "baseline": baseline,
            "live": live.iter().map(MockEntry::to_json).collect::<Vec<_>>(),
            "run": run,
        })
    }

    /// Apply `all` / `none` for an owner. Targets must be HTTP or native targets.
    pub(crate) fn select(
        &mut self,
        owner: MockOwner,
        mode: MockMode,
        targets: Vec<String>,
    ) -> Result<Vec<MockEntry>, String> {
        for target in &targets {
            match parse_target(target)? {
                MockTarget::Http { .. } | MockTarget::Native { .. } => {
                    compile(target)?;
                }
                MockTarget::Function { name } => {
                    return Err(format!(
                        "'{name}' is a Function name; the companion selects Functions"
                    ));
                }
            }
        }
        self.selection.set(owner.clone(), mode, targets);
        Ok(self.selection.entries(&owner).to_vec())
    }
}

/// A glob a handler key could use for this URL, whatever its query: `**` and
/// its path.
pub(crate) fn suggested_glob(url: &str) -> String {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|slash| &rest[slash..]))
        .unwrap_or("/");
    format!("**{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|key| key.to_string()).collect()
    }

    fn loaded(config: Option<Value>) -> Mocks {
        let mut mocks = Mocks::new();
        mocks
            .load(
                "app",
                "({})",
                &keys(&["POST **/sessions", "GET **/devices/*", "* **/devices/**"]),
                config.as_ref(),
            )
            .unwrap();
        mocks
    }

    #[test]
    fn keys_are_tried_in_order_and_counted() {
        let mut mocks = loaded(Some(json!({ "mock": "all" })));
        assert_eq!(
            mocks.decide("app", "get", "https://h/devices/1").0,
            MockDecision::Mock {
                key: "GET **/devices/*".into()
            }
        );
        assert_eq!(
            mocks.decide("app", "PATCH", "https://h/devices/1").0,
            MockDecision::Mock {
                key: "* **/devices/**".into()
            }
        );
        let set = mocks.set("app").unwrap();
        assert_eq!(set.keys[1].hits, 1);
        assert_eq!(set.keys[2].hits, 1);
        // Another app has no mocks: the real backend answers it.
        assert_eq!(
            mocks.decide("other", "GET", "https://h/devices/1").0,
            MockDecision::Real
        );
    }

    #[test]
    fn native_routes_are_selected_and_answered_like_http_calls() {
        let mut mocks = Mocks::new();
        mocks
            .load(
                "app",
                "({})",
                &keys(&["native notes.list", "native notes.*", "GET **/x"]),
                Some(&json!({ "mock": "none", "overrides": ["native notes.*"] })),
            )
            .unwrap();
        let call = |route| Call::Native { route };
        assert_eq!(
            mocks.decide_call("app", call("notes.list")).0,
            MockDecision::Mock {
                key: "native notes.list".into()
            }
        );
        assert_eq!(
            mocks.decide_call("app", call("notes.delete")).0,
            MockDecision::Mock {
                key: "native notes.*".into()
            }
        );
        // HTTP keys never answer a route, and a route outside the override is real.
        assert_eq!(
            mocks.decide_call("app", call("tags.list")).0,
            MockDecision::Real
        );
        mocks
            .select(MockOwner::Dev, MockMode::All, keys(&["native tags.*"]))
            .unwrap();
        let MockDecision::Unhandled { detail, .. } = mocks.decide_call("app", call("tags.list")).0
        else {
            panic!("expected unhandled");
        };
        assert_eq!(
            detail,
            "no mock handler for native tags.list; add 'native tags.list' to mocks/index.ts, \
             or run: lxdev mock none 'native tags.list'"
        );
        mocks
            .select(MockOwner::Dev, MockMode::None, keys(&["native notes.list"]))
            .unwrap();
        assert_eq!(
            mocks.decide_call("app", call("notes.list")).0,
            MockDecision::Real
        );
    }

    #[test]
    fn a_whole_all_uses_the_native_mocks_that_exist_and_none_turns_them_off() {
        let mut mocks = Mocks::new();
        let call = |route| Call::Native { route };
        // No mocks loaded: a native call stays real, an HTTP call is blocked.
        mocks
            .select(MockOwner::Dev, MockMode::All, Vec::new())
            .unwrap();
        assert_eq!(
            mocks.decide_call("app", call("notes.list")).0,
            MockDecision::Real
        );
        assert!(matches!(
            mocks.decide("app", "GET", "https://h/x").0,
            MockDecision::Unhandled { .. }
        ));
        mocks
            .load("app", "({})", &keys(&["native notes.list"]), None)
            .unwrap();
        assert_eq!(
            mocks.decide_call("app", call("notes.list")).0,
            MockDecision::Mock {
                key: "native notes.list".into()
            }
        );
        // A route without a key falls through to the host's route.
        assert_eq!(
            mocks.decide_call("app", call("notes.delete")).0,
            MockDecision::Real
        );
        mocks
            .select(MockOwner::Dev, MockMode::None, Vec::new())
            .unwrap();
        assert_eq!(
            mocks.decide_call("app", call("notes.list")).0,
            MockDecision::Real
        );
    }

    #[test]
    fn an_unhandled_call_names_the_key_to_add() {
        let mut mocks = loaded(Some(json!({ "mock": "all" })));
        let MockDecision::Unhandled { detail, first } = mocks
            .decide(
                "app",
                "GET",
                "https://api.example.com/sub/qoe/summary?token=secret",
            )
            .0
        else {
            panic!("expected unhandled");
        };
        assert_eq!(
            detail,
            "no mock handler for GET https://api.example.com/sub/qoe/summary?token=***; \
             add 'GET **/sub/qoe/summary' to mocks/index.ts, or run: lxdev mock none \
             'GET **/sub/qoe/summary'"
        );
        assert!(first);
        let _ = mocks
            .decide(
                "app",
                "GET",
                "https://api.example.com/sub/qoe/summary?token=secret",
            )
            .0;
        let set = mocks.set("app").unwrap();
        assert_eq!(set.unhandled.len(), 1);
        assert_eq!(set.unhandled[0].count, 2);
        assert_eq!(suggested_glob("https://h/a/b"), "**/a/b");
        assert_eq!(suggested_glob("https://h"), "**/");
    }

    #[test]
    fn a_key_an_earlier_one_hides_is_named() {
        let hidden = |list: &[&str]| {
            let mut mocks = Mocks::new();
            mocks.load("app", "({})", &keys(list), None).unwrap();
            mocks.hidden_keys("app")
        };
        let pair = |key: &str, first: &str| (key.to_string(), first.to_string());
        assert_eq!(
            hidden(&[
                "GET **/devices/*",
                "GET **/devices/7",
                "PATCH **/devices/7",
                "* **/users",
                "GET **/users",
                "native notes.*",
                "native notes.list",
                "native **",
                "native other.*",
            ]),
            [
                pair("GET **/devices/7", "GET **/devices/*"),
                pair("GET **/users", "* **/users"),
                pair("native notes.list", "native notes.*"),
                pair("native other.*", "native **"),
            ]
        );
        // The narrow key first, and a method only the later one takes.
        assert!(
            hidden(&[
                "GET **/devices/7",
                "GET **/devices/*",
                "* **/devices/*",
                "native notes.list",
                "native notes.*",
            ])
            .is_empty()
        );

        let mut mocks = Mocks::new();
        mocks
            .load("app", "({})", &keys(&["GET **/a/*", "GET **/a/1"]), None)
            .unwrap();
        let listed = &mocks.status()["apps"][0]["keys"];
        assert_eq!(listed[0], json!({ "key": "GET **/a/*", "hits": 0 }));
        assert_eq!(
            listed[1],
            json!({ "key": "GET **/a/1", "hits": 0, "hiddenBy": "GET **/a/*" })
        );
    }

    #[test]
    fn baseline_all_blocks_an_app_without_a_loaded_set() {
        let mut mocks = Mocks::new();
        mocks
            .selection
            .replace(MockOwner::Baseline, vec![MockEntry::Whole(MockMode::All)]);
        let (decision, layer) = mocks.decide(
            "missing.app",
            "GET",
            "https://api.example.com/orders?token=secret",
        );
        assert_eq!(layer, Some("--mock"));
        let MockDecision::Unhandled { detail, .. } = decision else {
            panic!("mock all must not fall through to the real backend");
        };
        assert!(detail.contains("no mock handlers loaded for missing.app"));
        assert!(detail.contains("token=***"));
        assert!(!detail.contains("token=secret"));
    }

    #[test]
    fn the_selection_layers_config_baseline_dev_and_run() {
        // No config: none.
        let mut mocks = loaded(None);
        assert_eq!(
            mocks.decide("app", "GET", "https://h/devices/1").0,
            MockDecision::Real
        );
        // Config `none` with an override that routes one key to mocks.
        let mut mocks = loaded(Some(
            json!({ "mock": "none", "overrides": ["GET **/devices/*"] }),
        ));
        assert!(matches!(
            mocks.decide("app", "GET", "https://h/devices/1").0,
            MockDecision::Mock { .. }
        ));
        assert_eq!(
            mocks.decide("app", "POST", "https://h/sessions").0,
            MockDecision::Real
        );
        // A baseline replaces the config as a whole, overrides included.
        mocks
            .selection
            .replace(MockOwner::Baseline, vec![MockEntry::Whole(MockMode::None)]);
        assert_eq!(
            mocks.decide("app", "GET", "https://h/devices/1").0,
            MockDecision::Real
        );
        // Dev targets win for what they match.
        mocks
            .select(MockOwner::Dev, MockMode::All, keys(&["POST **/sessions"]))
            .unwrap();
        assert!(matches!(
            mocks.decide("app", "POST", "https://h/sessions").0,
            MockDecision::Mock { .. }
        ));
        // A run's own selection (`lxdev test --mock`) sits over them, and is dropped with it.
        mocks
            .select(MockOwner::Run("r".into()), MockMode::None, Vec::new())
            .unwrap();
        assert_eq!(
            mocks.decide("app", "POST", "https://h/sessions").0,
            MockDecision::Real
        );
        mocks.selection.drop_runs();
        assert!(matches!(
            mocks.decide("app", "POST", "https://h/sessions").0,
            MockDecision::Mock { .. }
        ));
        // Function names belong to the companion.
        let err = mocks
            .select(MockOwner::Dev, MockMode::All, keys(&["orders.submit"]))
            .unwrap_err();
        assert!(err.contains("Function name"), "{err}");
        let err = mocks
            .select(MockOwner::Dev, MockMode::All, keys(&["**/x"]))
            .unwrap_err();
        assert!(err.contains("is not a target"), "{err}");
    }

    #[test]
    fn loads_are_all_or_nothing_and_generations_move() {
        let mut mocks = loaded(Some(json!({ "mock": "all" })));
        let first = mocks.set("app").unwrap().generation;
        let _ = mocks.decide("app", "GET", "https://h/devices/1").0;
        let err = mocks
            .load("app", "({})", &keys(&["GET/devices"]), None)
            .unwrap_err();
        assert!(
            err.starts_with("mocks/index.ts: 'GET/devices' is not a target"),
            "{err}"
        );
        let err = mocks
            .load(
                "app",
                "({})",
                &keys(&["GET **/a"]),
                Some(&json!({ "mock": "on" })),
            )
            .unwrap_err();
        assert_eq!(
            err,
            "mocks/config.json: mock must be \"all\" or \"none\", got \"on\""
        );
        let err = mocks
            .load("app", "({})", &keys(&["GET **/a", "GET **/a"]), None)
            .unwrap_err();
        assert!(err.contains("listed twice"), "{err}");
        // The previous set still answers.
        let set = mocks.set("app").unwrap();
        assert_eq!((set.generation, set.keys.len()), (first, 3));

        // A reload starts handler state and hits over, and moves the generation.
        let generation = mocks
            .load(
                "app",
                "({})",
                &keys(&["GET **/devices/*"]),
                Some(&json!({ "mock": "all" })),
            )
            .unwrap();
        assert!(generation > first);
        let set = mocks.set("app").unwrap();
        assert_eq!((set.keys[0].hits, set.fresh), (0, Fresh::Reload));
        mocks.decide("app", "GET", "https://h/devices/1");
        assert_eq!(mocks.set("app").unwrap().keys[0].hits, 1);
        let reset = mocks.reset(None, Fresh::Spec);
        assert_eq!(reset.len(), 1);
        assert!(reset[0].1 > generation);
        let set = mocks.set("app").unwrap();
        assert_eq!((set.keys[0].hits, set.fresh), (0, Fresh::Spec));
    }

    #[test]
    fn an_unloaded_app_has_no_mocks_left() {
        let mut mocks = loaded(Some(json!({ "mock": "all" })));
        assert!(mocks.unload("app"));
        assert!(mocks.set("app").is_none());
        assert_eq!(mocks.status()["apps"], json!([]));
        // Nothing can answer with mocks for it now.
        assert!(!matches!(
            mocks.decide("app", "GET", "https://h/devices/1").0,
            MockDecision::Mock { .. }
        ));
        assert!(!mocks.unload("app"), "a second unload has nothing to drop");
    }

    #[test]
    fn status_reports_the_selection_handlers_and_diagnostics() {
        let mut mocks = loaded(Some(
            json!({ "mock": "all", "overrides": ["GET **/qoe/*"] }),
        ));
        mocks.decide("app", "GET", "https://h/devices/1");
        mocks.decide("app", "GET", "https://h/insights");
        mocks.failed("app", "GET **/devices/*", "TypeError: x is undefined");
        let status = mocks.status();
        let app = &status["apps"][0];
        assert_eq!(
            app["selection"],
            "all — from mocks/config.json · real: GET **/qoe/*"
        );
        assert_eq!(app["handlers"], 3);
        assert_eq!(
            app["keys"][1],
            json!({ "key": "GET **/devices/*", "hits": 1 })
        );
        assert_eq!(app["unhandled"][0]["url"], "https://h/insights");
        assert_eq!(app["errors"][0]["count"], 1);
        assert_eq!(app["fresh"]["reason"], "load");

        mocks
            .select(MockOwner::Dev, MockMode::None, Vec::new())
            .unwrap();
        let status = mocks.status();
        assert_eq!(
            status["apps"][0]["selection"],
            "none — live (lxdev mock none) over mocks/config.json: all, 1 real override; lxdev \
             mock reset to return"
        );
        assert_eq!(status["live"], json!([{ "mode": "none" }]));
        mocks
            .select(MockOwner::Run("r".into()), MockMode::All, Vec::new())
            .unwrap();
        assert_eq!(
            mocks.status()["apps"][0]["selection"],
            "all — from lxdev test --mock, for the running test"
        );

        let plain = loaded(None);
        assert_eq!(
            plain.status()["apps"][0]["selection"],
            "none — default (no mocks/config.json)"
        );
    }
}
