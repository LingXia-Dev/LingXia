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
    describe_selection, native_route_matches, native_routes_meet, parse_handler_key, parse_target,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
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
            // As for a URL: characters no glob writes stand in for the wildcards.
            (Self::Native(glob), Self::Native(other)) => {
                let long = other.replace("**", &["\u{2}"; 8].join("."));
                let mut short: Vec<&str> = other.split('.').filter(|name| *name != "**").collect();
                if short.is_empty() {
                    short.push("\u{2}");
                }
                glob == other
                    || [long, short.join(".")]
                        .iter()
                        .all(|route| native_route_matches(glob, &route.replace('*', "\u{1}")))
            }
            _ => false,
        }
    }

    /// Whether both may take one call that neither's samples show.
    fn may_meet(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Http(method, url), Self::Http(other_method, other_url)) => {
                (method.is_none() || other_method.is_none() || method == other_method)
                    && url.may_meet(other_url)
            }
            (Self::Native(glob), Self::Native(other)) => native_routes_meet(glob, other),
            _ => false,
        }
    }

    /// Calls this matches, one per alternative; none for a regex.
    fn samples(&self) -> Vec<Sample> {
        match self {
            Self::Http(method, url) => url
                .samples()
                .into_iter()
                .map(|url| Sample::Http(method.clone(), url))
                .collect(),
            Self::Native(route) => vec![Sample::Native(
                route.replace("**", "*.*").replace('*', "~~"),
            )],
        }
    }
}

/// One call a target matches.
enum Sample {
    /// Without a method the target takes any.
    Http(Option<String>, String),
    Native(String),
}

impl Sample {
    /// The call, for `key`: where the target takes any method it is the key's,
    /// or one no target would name.
    fn call<'a>(&'a self, key: &'a Matcher) -> Call<'a> {
        match self {
            Self::Http(method, url) => {
                let keys = match key {
                    Matcher::Http(method, _) => method.as_deref(),
                    Matcher::Native(_) => None,
                };
                Call::Http {
                    method: method.as_deref().or(keys).unwrap_or("ANY"),
                    url,
                }
            }
            Self::Native(route) => Call::Native { route },
        }
    }
}

/// A selected target, compiled, with calls it takes.
struct Named {
    mode: MockMode,
    matcher: Arc<Matcher>,
    samples: Vec<Sample>,
}

/// The one answer all of `selected` give, or `mixed`.
fn one_or_mixed(mut selected: impl Iterator<Item = &'static str>) -> &'static str {
    let first = selected.next().unwrap_or("real");
    if selected.all(|one| one == first) {
        first
    } else {
        "mixed"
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
    /// The lxapp's Logic started again.
    Restart,
}

impl Fresh {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Load => "load",
            Self::Reload => "reload",
            Self::Reset => "reset",
            Self::Spec => "spec",
            Self::Restart => "restart",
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
    compiled: RefCell<BTreeMap<String, Option<Arc<Matcher>>>>,
}

impl Mocks {
    pub(crate) const fn new() -> Self {
        Self {
            sets: Vec::new(),
            selection: Selection::new(),
            next_generation: 0,
            compiled: RefCell::new(BTreeMap::new()),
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
            for (index, target) in config.overrides.iter().enumerate() {
                compile(target)
                    .map_err(|err| format!("mocks/config.json: overrides[{index}]: {err}"))?;
            }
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

    /// `appid`'s Logic is starting and evaluates its handlers anew: state they
    /// have by now starts over.
    pub(crate) fn logic_starts(&mut self, appid: &str) {
        if self
            .set(appid)
            .is_some_and(|set| set.keys.iter().any(|key| key.hits > 0))
        {
            self.reset(Some(appid), Fresh::Restart);
        }
    }

    /// Drop every set and the session's selections: the dev session ended. A
    /// test run may outlive the connection, and what it selected holds: under
    /// `--mock all` nothing goes real until the handlers are back.
    pub(crate) fn clear(&mut self) {
        self.sets.clear();
        self.selection.keep_runs();
    }

    /// `None` for an uncompilable target (never installed; defensive).
    fn target(&self, target: &str) -> Option<Arc<Matcher>> {
        let mut compiled = self.compiled.borrow_mut();
        if !compiled.contains_key(target) {
            compiled.insert(target.to_string(), compile(target).ok().map(Arc::new));
        }
        compiled[target].clone()
    }

    fn target_matches(&self, target: &str, call: Call<'_>) -> bool {
        self.target(target)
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

    /// Every entry that can decide a call of `set`'s app, first to last.
    fn entries_for<'a>(&'a self, set: Option<&'a MockSet>) -> impl Iterator<Item = &'a MockEntry> {
        let newest_first = |selection: &'a Selection| {
            selection
                .owners()
                .into_iter()
                .flat_map(move |owner| selection.entries(owner).iter().rev())
        };
        newest_first(&self.selection).chain(
            set.into_iter()
                .flat_map(move |set| newest_first(&set.config_selection)),
        )
    }

    /// What a call no target names gets.
    fn rest(&self, set: Option<&MockSet>) -> MockMode {
        self.entries_for(set)
            .find(|entry| matches!(entry, MockEntry::Whole(_)))
            .map_or(MockMode::None, MockEntry::mode)
    }

    /// The targets that decide calls of `set`'s app, first to last, without
    /// those a newer one or a whole value took over.
    fn named(&self, set: Option<&MockSet>) -> Vec<Named> {
        let mut named: Vec<Named> = Vec::new();
        for entry in self.entries_for(set) {
            let MockEntry::Targets(mode, targets) = entry else {
                break;
            };
            for matcher in targets.iter().filter_map(|target| self.target(target)) {
                if !named.iter().any(|newer| newer.matcher.covers(&matcher)) {
                    named.push(Named {
                        mode: *mode,
                        samples: matcher.samples(),
                        matcher,
                    });
                }
            }
        }
        named
    }

    /// What every call of the app gets: the `rest`, its keys, and the targets
    /// no key takes.
    fn whole(&self, set: Option<&MockSet>, named: &[Named], keys: &[&'static str]) -> &'static str {
        let targets = named.iter().map(|target| target.mode.noun());
        one_or_mixed(
            std::iter::once(self.rest(set).noun())
                .chain(keys.iter().copied())
                .chain(targets),
        )
    }

    /// What the selection says for the calls `key` matches: `mock`, `real`, or
    /// `mixed` when some go the other way, or may. It asks for the key's own
    /// calls and for those the `named` targets share with it.
    fn selected_for(&self, set: &MockSet, key: &MockKey, named: &[Named]) -> &'static str {
        let own = key.matcher.samples();
        let shared = named
            .iter()
            .flat_map(|target| &target.samples)
            .filter(|sample| key.matcher.matches(sample.call(&key.matcher)));
        let mut seen: Vec<MockMode> = own
            .iter()
            .chain(shared)
            .map(|sample| self.selected(&set.appid, sample.call(&key.matcher)).0)
            .collect();
        // Up to the target that takes the whole key, nothing older counts.
        let covering = named
            .iter()
            .position(|target| target.matcher.covers(&key.matcher));
        let partial: Vec<MockMode> = named[..covering.unwrap_or(named.len())]
            .iter()
            .filter(|target| target.matcher.may_meet(&key.matcher))
            .map(|target| target.mode)
            .collect();
        // What they leave goes on to it; a regex key has no call of its own to ask for.
        if own.is_empty() || !partial.is_empty() {
            seen.push(covering.map_or_else(|| self.rest(Some(set)), |index| named[index].mode));
        }
        seen.extend(partial);
        one_or_mixed(seen.into_iter().map(MockMode::noun))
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
                let suggested = suggested_key(&method, &shown);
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
    /// started with `--mock`; what a call no target names gets (`rest`) and
    /// what every call gets (`whole`), both also at the top for an app
    /// without mocks; its handlers, what the selection says for their calls
    /// (`selected`) and their hits since the handler state started over
    /// (`fresh`), unhandled calls and handler errors; the session's baseline
    /// and live entries, and the whole value of a run started with `--mock`.
    pub(crate) fn status(&self) -> Value {
        let baseline = self.baseline();
        let live = self.selection.entries(&MockOwner::Dev);
        let run = self.run_mode();
        let apps: Vec<Value> = self
            .sets
            .iter()
            .map(|set| {
                let named = self.named(Some(set));
                let selected: Vec<&'static str> = set
                    .keys
                    .iter()
                    .map(|key| self.selected_for(set, key, &named))
                    .collect();
                json!({
                    "appid": set.appid,
                    "selection": match run {
                        Some(mode) => format!("{mode} — from lxdev test --mock, for the running test"),
                        None => describe_selection(set.config.as_ref(), baseline, live),
                    },
                    "rest": self.rest(Some(set)).noun(),
                    "whole": self.whole(Some(set), &named, &selected),
                    "config": set.config,
                    "handlers": set.keys.len(),
                    "keys": set.keys.iter().zip(&selected).map(|(key, selected)| {
                        let mut entry = json!({
                            "key": key.key,
                            "hits": key.hits,
                            "selected": selected,
                        });
                        if let Some(first) = &key.hidden_by {
                            entry["hiddenBy"] = json!(first);
                        }
                        entry
                    }).collect::<Vec<_>>(),
                    "unhandled": set.unhandled.iter().map(|entry| json!({
                        "method": entry.method,
                        "url": entry.url,
                        "key": suggested_key(&entry.method, &entry.url),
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
            "rest": self.rest(None).noun(),
            "whole": self.whole(None, &self.named(None), &[]),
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
        let targets = runtime_targets(&targets)?;
        self.selection.set(owner.clone(), mode, targets);
        Ok(self.selection.entries(&owner).to_vec())
    }
}

/// The targets as [`MockTarget::label`] writes them, each once; an error for
/// one the runtime does not select.
pub(crate) fn runtime_targets(targets: &[String]) -> Result<Vec<String>, String> {
    let mut labels: Vec<String> = Vec::new();
    for target in targets {
        let parsed = parse_target(target)?;
        if let MockTarget::Function { name } = &parsed {
            return Err(format!(
                "'{name}' is a Function name; the companion selects Functions"
            ));
        }
        compile(target)?;
        let label = parsed.label();
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    Ok(labels)
}

/// The handler key to add for a call shown as `method` and `url`.
fn suggested_key(method: &str, url: &str) -> String {
    if method == NATIVE_PREFIX {
        format!("{NATIVE_PREFIX} {url}")
    } else {
        format!("{method} {}", suggested_glob(url))
    }
}

/// What a handler key could use for this URL, whatever its query: `**` and its
/// path, or a regex for a path a glob would read as more than itself.
pub(crate) fn suggested_glob(url: &str) -> String {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|slash| &rest[slash..]))
        .unwrap_or("/");
    if path.contains(['*', '{', '}']) {
        return format!("/{}(\\?|$)/", regex::escape(path));
    }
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
    fn a_key_says_what_the_selection_does_with_its_calls() {
        let mut mocks = Mocks::new();
        mocks
            .load(
                "app",
                "({})",
                &keys(&[
                    "GET **/qoe/summary",
                    "* **/devices/*",
                    "native notes.list",
                    "GET /v[12]/",
                    "GET **/files/**",
                ]),
                Some(&json!({ "mock": "all", "overrides": ["GET **/qoe/*"] })),
            )
            .unwrap();
        let selected = |mocks: &Mocks| -> Vec<String> {
            mocks.status()["apps"][0]["keys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|key| key["selected"].as_str().unwrap().to_string())
                .collect()
        };
        // `/qoe/v1` is both the override's and the regex's.
        // The files handler also matches /files/qoe/v1, sent to the network.
        assert_eq!(
            mocks.decide("app", "GET", "https://h/files/qoe/v1").0,
            MockDecision::Real
        );
        assert_eq!(selected(&mocks), ["real", "mock", "mock", "mixed", "mixed"]);
        // A narrower target takes some of a key's calls, the key itself all of them.
        for (mode, target, expected) in [
            (MockMode::None, "GET **/devices/7", "mixed"),
            (MockMode::All, "GET **/devices/7", "mock"),
            (MockMode::None, "* **/devices/*", "real"),
            (MockMode::All, "* **/devices/*", "mock"),
            (MockMode::None, "* **/dev*/**", "real"),
            (MockMode::All, "GET **/devices/*", "mixed"),
        ] {
            mocks.select(MockOwner::Dev, mode, keys(&[target])).unwrap();
            assert_eq!(selected(&mocks)[1], expected, "{mode} {target}");
        }
        // A whole value replaces the layers below it.
        mocks
            .select(MockOwner::Dev, MockMode::None, Vec::new())
            .unwrap();
        assert_eq!(selected(&mocks), ["real"; 5]);
        mocks
            .select(
                MockOwner::Dev,
                MockMode::All,
                keys(&["native notes.*", "GET /v[12]/"]),
            )
            .unwrap();
        // The live regex also selects the versioned prefix of the summary endpoint.
        assert!(matches!(
            mocks.decide("app", "GET", "https://h/v1/qoe/summary").0,
            MockDecision::Mock { .. }
        ));
        assert_eq!(
            mocks.decide("app", "GET", "https://h/qoe/summary").0,
            MockDecision::Real
        );
        assert_eq!(
            selected(&mocks),
            ["mixed", "mixed", "mock", "mock", "mixed"]
        );
        // `*` leaves out what `**` also takes, and `?` the calls with a query.
        for (target, key) in [("GET **/files/*", 4), ("GET **/qoe/summary?", 0)] {
            mocks
                .select(MockOwner::Dev, MockMode::All, keys(&[target]))
                .unwrap();
            assert_eq!(selected(&mocks)[key], "mixed", "{target}");
        }
    }

    #[test]
    fn a_regex_can_match_the_prefix_of_a_mocked_write() {
        let mut mocks = Mocks::new();
        mocks
            .load(
                "app",
                "({})",
                &keys(&["POST **/orders"]),
                Some(&json!({"mock":"all"})),
            )
            .unwrap();
        mocks
            .select(MockOwner::Dev, MockMode::None, keys(&["POST /private/"]))
            .unwrap();
        assert_eq!(
            mocks
                .decide("app", "POST", "https://api.test/private/orders")
                .0,
            MockDecision::Real
        );
        assert!(matches!(
            mocks
                .decide("app", "POST", "https://api.test/public/orders")
                .0,
            MockDecision::Mock { .. }
        ));
        assert_eq!(mocks.status()["apps"][0]["keys"][0]["selected"], "mixed");
    }

    #[test]
    fn a_target_that_takes_part_of_a_key_leaves_it_mixed() {
        for (key, layers, expected) in [
            // Each of `{a,b}` counts, and two targets can take them all.
            ("GET **/{a,b}", vec![(MockMode::None, "GET **/a")], "mixed"),
            (
                "GET **/{a,b}",
                vec![(MockMode::None, "GET **/a"), (MockMode::None, "GET **/b")],
                "real",
            ),
            // A target may name what a wildcard stands for.
            (
                "GET **/devices/*",
                vec![(MockMode::None, "GET **/devices/any")],
                "mixed",
            ),
            // A regex may take some of a key's calls, unless the key is plain.
            (
                "GET **/devices/*",
                vec![(MockMode::None, "GET /devices/[0-9]+/")],
                "mixed",
            ),
            ("GET **", vec![(MockMode::None, "GET /private/")], "mixed"),
            (
                "GET **/orders",
                vec![(MockMode::None, "GET /private/")],
                "mixed",
            ),
            (
                "GET **/orders",
                vec![(MockMode::None, "GET /orders/")],
                "real",
            ),
            // A regex takes a stand-in for a wildcard, or the query that may not be there.
            (
                "GET **/devices/*",
                vec![(MockMode::None, "GET /devices\\/[^0-9]/")],
                "mixed",
            ),
            (
                "GET **/orders",
                vec![(MockMode::None, "GET /\\?/")],
                "mixed",
            ),
            // One host's calls are among those of a key for any host.
            (
                "GET **/devices/*",
                vec![(MockMode::None, "GET https://h/**")],
                "mixed",
            ),
            (
                "GET https://h/**",
                vec![(MockMode::None, "GET **/devices/*")],
                "mixed",
            ),
            (
                "GET https://h/orders",
                vec![(MockMode::None, "GET /page=2/")],
                "mixed",
            ),
            (
                "GET https://h/orders",
                vec![(MockMode::None, "GET /\\?preview$/")],
                "mixed",
            ),
            // Whatever the method is includes the key's.
            (
                "GET https://h/devices/*",
                vec![(MockMode::None, "* https://h/devices/1")],
                "mixed",
            ),
            (
                "native notes.*.get",
                vec![(MockMode::None, "native notes.user.*")],
                "mixed",
            ),
            (
                "native notes.*",
                vec![(MockMode::None, "native **.list")],
                "mixed",
            ),
            (
                "native notes.*",
                vec![(MockMode::None, "native files.*")],
                "mock",
            ),
            (
                "POST **/checkout",
                vec![(MockMode::None, "POST **/pay?mode=live")],
                "mixed",
            ),
            // Both patterns match /orders/42/submit, but neither sample does.
            (
                "POST **/orders/*/submit",
                vec![(MockMode::None, "POST **/orders/42/*")],
                "mixed",
            ),
            // The leading ** can also absorb a path prefix (/devices/orders).
            (
                "GET **/devices/*",
                vec![(MockMode::None, "GET **/orders")],
                "mixed",
            ),
            // Another key's target is not among them.
            (
                "GET **/devices/*",
                vec![(MockMode::None, "GET **/orders/list")],
                "mock",
            ),
            // What takes every URL takes a regex's too; the rest shows where a target names one.
            ("GET /v[12]/", vec![(MockMode::None, "GET **")], "real"),
            ("GET /v[12]/", vec![(MockMode::None, "POST **")], "mock"),
            ("GET /v[12]/", vec![(MockMode::None, "GET **/v1")], "mixed"),
            (
                "GET /v[12]/",
                vec![(MockMode::None, "GET **/v1"), (MockMode::All, "GET **")],
                "mock",
            ),
        ] {
            let mut mocks = Mocks::new();
            mocks
                .load(
                    "app",
                    "({})",
                    &keys(&[key]),
                    Some(&json!({ "mock": "all" })),
                )
                .unwrap();
            for (mode, target) in &layers {
                mocks
                    .select(MockOwner::Dev, *mode, keys(&[target]))
                    .unwrap();
            }
            assert_eq!(
                mocks.status()["apps"][0]["keys"][0]["selected"],
                expected,
                "{key} {layers:?}"
            );
        }
    }

    #[test]
    fn the_whole_answer_counts_the_calls_no_handler_takes() {
        let whole = |config: Value, live: &[(MockMode, &[&str])]| {
            let mut mocks = Mocks::new();
            mocks
                .load("app", "({})", &keys(&["GET **/orders"]), Some(&config))
                .unwrap();
            for (mode, targets) in live {
                mocks.select(MockOwner::Dev, *mode, keys(targets)).unwrap();
            }
            let status = mocks.status();
            (
                status["apps"][0]["whole"].as_str().unwrap().to_string(),
                status["whole"].as_str().unwrap().to_string(),
            )
        };
        let all = || json!({ "mock": "all" });
        for (config, live, app, session) in [
            (all(), &[][..], "mock", "real"),
            (
                json!({ "mock": "all", "overrides": ["GET **/payments"] }),
                &[],
                "mixed",
                "real",
            ),
            (
                all(),
                &[(MockMode::None, &["GET **/orders"][..])],
                "mixed",
                "real",
            ),
            // There and back again.
            (
                all(),
                &[
                    (MockMode::None, &["GET **/orders"][..]),
                    (MockMode::All, &["GET **/orders"][..]),
                ],
                "mock",
                "mixed",
            ),
            // A wider target leaves nothing of the older one.
            (
                all(),
                &[
                    (MockMode::None, &["GET **/orders/*", "native notes.*"][..]),
                    (MockMode::All, &["GET **/orders/**", "native notes.**"][..]),
                ],
                "mock",
                "mixed",
            ),
            (all(), &[(MockMode::None, &[][..])], "real", "real"),
        ] {
            assert_eq!(
                whole(config.clone(), live),
                (app.to_string(), session.to_string()),
                "{config} {live:?}"
            );
        }
    }

    #[test]
    fn an_app_that_starts_again_starts_its_handlers_over() {
        let mut mocks = Mocks::new();
        let all = json!({ "mock": "all" });
        for appid in ["app", "other"] {
            mocks
                .load(appid, "({})", &keys(&["GET **/a"]), Some(&all))
                .unwrap();
        }
        // The first start, and any before a handler was used.
        mocks.logic_starts("app");
        mocks.logic_starts("app");
        for appid in ["app", "other"] {
            mocks.decide(appid, "GET", "https://h/a");
        }
        let state = |mocks: &Mocks| -> Vec<(String, u64)> {
            let status = mocks.status();
            let apps = status["apps"].as_array().unwrap();
            apps.iter()
                .map(|app| {
                    (
                        app["fresh"]["reason"].as_str().unwrap().to_string(),
                        app["keys"][0]["hits"].as_u64().unwrap(),
                    )
                })
                .collect()
        };
        assert_eq!(state(&mocks), [("load".into(), 1), ("load".into(), 1)]);
        mocks.logic_starts("app");
        assert_eq!(state(&mocks), [("restart".into(), 0), ("load".into(), 1)]);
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
        assert_eq!(
            mocks.status()["apps"][0]["unhandled"][0]["key"],
            "GET **/sub/qoe/summary"
        );
        assert_eq!(suggested_glob("https://h/a/b"), "**/a/b");
        assert_eq!(suggested_glob("https://h"), "**/");
        let regex = suggested_glob("https://h/items/{id}?a=1");
        assert_eq!(regex, r"//items/\{id\}(\?|$)/");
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
                "native *.*.*.**",
                "native **",
            ])
            .is_empty()
        );

        let mut mocks = Mocks::new();
        mocks
            .load("app", "({})", &keys(&["GET **/a/*", "GET **/a/1"]), None)
            .unwrap();
        let listed = &mocks.status()["apps"][0]["keys"];
        assert_eq!(
            listed[0],
            json!({ "key": "GET **/a/*", "hits": 0, "selected": "real" })
        );
        assert_eq!(
            listed[1],
            json!({ "key": "GET **/a/1", "hits": 0, "selected": "real", "hiddenBy": "GET **/a/*" })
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
        // The connection ends under a run: its `--mock all` still lets nothing out.
        for owner in [MockOwner::Dev, MockOwner::Run("r".into())] {
            mocks.select(owner, MockMode::All, Vec::new()).unwrap();
        }
        mocks.clear();
        assert!(mocks.selection.entries(&MockOwner::Dev).is_empty());
        assert!(matches!(
            mocks.decide("app", "GET", "https://h/a").0,
            MockDecision::Unhandled { .. }
        ));
        // One target however it is written.
        mocks
            .select(
                MockOwner::Dev,
                MockMode::None,
                keys(&["get  **/a", "GET **/a"]),
            )
            .unwrap();
        mocks
            .select(MockOwner::Dev, MockMode::All, keys(&["GET **/a"]))
            .unwrap();
        assert_eq!(
            mocks.selection.entries(&MockOwner::Dev),
            [MockEntry::Targets(MockMode::All, keys(&["GET **/a"]))]
        );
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
        // Its config decides; an app without mocks has none.
        assert_eq!(
            (&app["rest"], &status["rest"]),
            (&json!("mock"), &json!("real"))
        );
        assert_eq!(
            app["keys"][1],
            json!({ "key": "GET **/devices/*", "hits": 1, "selected": "mock" })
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

        assert_eq!(status["rest"], "real");
        assert_eq!(mocks.status()["apps"][0]["rest"], "mock");

        let plain = loaded(None);
        assert_eq!(
            plain.status()["apps"][0]["selection"],
            "none — default (no mocks/config.json)"
        );
    }
}
