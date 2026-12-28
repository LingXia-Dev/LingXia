//! Route table for test network interception: matching, fulfillment specs,
//! and the matched-request log. Pure Rust so it is unit-testable without a
//! JS engine; `super` adapts it to the automation driver and Logic `fetch`.

use super::capture::{CallLog, Captures, Observed, Settled, Source};
use super::mocks::{Call, MOCK_HOLDER, MockDecision, Mocks};
use lingxia_control_protocol::scenario::Matcher;
use regex::Regex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// Matched-request entries kept per process; the oldest are dropped first.
const MAX_LOG_ENTRIES: usize = 1_000;
/// Fulfillment bodies are test fixtures, not payload transfer.
pub(crate) const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
/// Request bodies are recorded as text up to this many bytes.
pub(crate) const MAX_REQUEST_BODY_BYTES: usize = 64 * 1024;
/// Recorded request bodies kept per process across all entries.
const MAX_LOG_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Longest fulfillment delay a route may ask for.
pub(crate) const MAX_DELAY_MS: u32 = 30_000;
/// Owner of the routes a dev session installed with `lxdev mock use`. Automation run ids are UUIDs, so it never collides with one.
pub(crate) const DEV_SESSION_OWNER: &str = "@dev-session";

#[derive(Debug, Clone)]
pub(crate) enum UrlMatcher {
    Glob {
        pattern: String,
        regex: Regex,
        /// The pattern has a `?`, so it covers the query too.
        query: bool,
    },
    Regex {
        source: String,
        flags: String,
        regex: Regex,
    },
}

impl UrlMatcher {
    /// URL glob: `**` matches any run of characters, `*` any run without `/`,
    /// `{a,b}` alternatives, everything else is literal. A glob without `?`
    /// matches whatever the query is; one with `?` covers the query as well,
    /// where a URL without a query has an empty one (`/a?` is `/a` alone).
    /// The fragment never counts: it is not part of the request.
    pub(crate) fn glob(pattern: &str) -> Result<Self, String> {
        if pattern.is_empty() {
            return Err("route URL pattern must not be empty".into());
        }
        let mut out = String::from("^");
        let mut chars = pattern.chars().peekable();
        let mut in_group = false;
        while let Some(c) = chars.next() {
            match c {
                '*' if chars.peek() == Some(&'*') => {
                    chars.next();
                    out.push_str(".*");
                }
                '*' => out.push_str("[^/]*"),
                '{' if !in_group => {
                    in_group = true;
                    out.push_str("(?:");
                }
                '}' if in_group => {
                    in_group = false;
                    out.push(')');
                }
                ',' if in_group => out.push('|'),
                // Whether a glob writes a query holds for all of it.
                '?' if in_group => {
                    return Err(format!(
                        "route URL pattern '{pattern}' has a '?' inside '{{…}}'; write a pattern \
                         for each"
                    ));
                }
                other => out.push_str(&regex::escape(other.encode_utf8(&mut [0; 4]))),
            }
        }
        if pattern.contains('#') {
            return Err(format!(
                "route URL pattern '{pattern}' has a '#'; a URL is matched without its fragment"
            ));
        }
        if in_group {
            return Err(format!(
                "route URL pattern '{pattern}' has an unclosed '{{'"
            ));
        }
        out.push('$');
        let regex = Regex::new(&out).map_err(|err| format!("invalid URL glob: {err}"))?;
        Ok(Self::Glob {
            pattern: pattern.to_string(),
            regex,
            query: pattern.contains('?'),
        })
    }

    /// A JS `RegExp` (`source` + `flags`), searched like `RegExp.test`.
    /// Rust `regex` syntax applies: no lookaround or backreferences.
    pub(crate) fn regex(source: &str, flags: &str) -> Result<Self, String> {
        let mut inline = String::new();
        for flag in flags.chars() {
            match flag {
                'i' | 's' | 'm' => inline.push(flag),
                // Stateful or encoding flags do not change a single test.
                'g' | 'y' | 'u' | 'd' | 'v' => {}
                other => return Err(format!("unsupported RegExp flag '{other}'")),
            }
        }
        let pattern = if inline.is_empty() {
            source.to_string()
        } else {
            format!("(?{inline}){source}")
        };
        let regex = Regex::new(&pattern)
            .map_err(|err| format!("route RegExp /{source}/{flags} is not supported: {err}"))?;
        Ok(Self::Regex {
            source: source.to_string(),
            flags: flags.to_string(),
            regex,
        })
    }

    pub(crate) fn is_match(&self, url: &str) -> bool {
        match self {
            Self::Glob { regex, query, .. } => {
                let url = url.split('#').next().unwrap_or(url);
                match (query, url.split_once('?')) {
                    (true, None) => regex.is_match(&format!("{url}?")),
                    (false, Some((base, _))) => regex.is_match(base),
                    _ => regex.is_match(url),
                }
            }
            Self::Regex { regex, .. } => regex.is_match(url),
        }
    }

    /// Whether this certainly matches every URL `other` matches. Only what
    /// can be proven is claimed.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Glob { pattern, .. }, _) if pattern == "**" => true,
            (
                Self::Regex { source, flags, .. },
                Self::Regex {
                    source: covered,
                    flags: covered_flags,
                    ..
                },
            ) => source == covered && flags == covered_flags,
            // Plain text that the pattern writes before its query.
            (Self::Regex { source, .. }, Self::Glob { pattern, .. }) => {
                let base = pattern.split('?').next().unwrap_or(pattern);
                literal(source).is_some_and(|text| {
                    stand_ins(base)
                        .is_some_and(|urls| urls.iter().flatten().all(|url| url.contains(&text)))
                })
            }
            (Self::Glob { .. }, Self::Regex { .. }) => false,
            (
                Self::Glob { pattern, query, .. },
                Self::Glob {
                    pattern: covered,
                    query: covered_query,
                    ..
                },
            ) => {
                if pattern == covered {
                    return true;
                }
                // Without `?`, `other` matches every query; this one may not. And a
                // wildcard before a query reaches into the query itself:
                // `**/a?b=1` also matches `/x?next=/a?b=1`, whose path is `/x`.
                let reaches = covered
                    .split('?')
                    .next()
                    .is_some_and(|base| base.contains('*'));
                if *query && !covered_query || !*query && *covered_query && reaches {
                    return false;
                }
                // One of its alternatives takes all of a covered one: two that share the
                // stand-ins may leave out what lies between.
                let (own, all) = alternatives(pattern);
                if !all {
                    return false;
                }
                let own: Vec<Self> = match own.as_slice() {
                    [_] => Vec::new(),
                    own => own
                        .iter()
                        .filter_map(|glob| Self::glob(glob).ok())
                        .collect(),
                };
                let own: Vec<&Self> = if own.is_empty() {
                    vec![self]
                } else {
                    own.iter().collect()
                };
                stand_ins(covered).is_some_and(|covered| {
                    covered.iter().all(|urls| {
                        own.iter()
                            .any(|glob| urls.iter().all(|url| glob.is_match(url)))
                    })
                })
            }
        }
    }

    /// Whether both may match one URL that [`samples`](Self::samples) of
    /// neither shows, or that they show for more than there is: a regex may
    /// take a sample for what stands in for a wildcard.
    pub(crate) fn may_meet(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Glob { pattern, .. }, Self::Glob { pattern: other, .. }) => {
                let ((globs, all), (others, all_others)) =
                    (alternatives(pattern), alternatives(other));
                // A sample shows all there is of a glob that leaves nothing open.
                let exact = |glob: &str, other: &str| {
                    !glob.contains('*') && (glob.contains('?') || !other.contains('?'))
                };
                let meet = |glob: &str, other: &str| {
                    !exact(glob, other) && !exact(other, glob) && paths_meet(glob, other)
                };
                // Two literal suffixes are covered by the longer one's sample.
                // Wildcards can intersect at a URL neither sample contains.
                let literal_suffix = |glob: &str| {
                    glob.strip_prefix("**/")
                        .is_some_and(|tail| !tail.contains(['*', '?']))
                };
                !all || !all_others
                    || globs.iter().any(|glob| {
                        others.iter().any(|other| {
                            !(literal_suffix(glob) && literal_suffix(other)) && meet(glob, other)
                        })
                    })
            }
            (Self::Regex { .. }, Self::Regex { .. }) => true,
            (
                Self::Regex {
                    source,
                    regex,
                    flags,
                },
                glob @ Self::Glob { pattern, query, .. },
            )
            | (
                glob @ Self::Glob { pattern, query, .. },
                Self::Regex {
                    source,
                    regex,
                    flags,
                },
            ) => {
                // An anchored, mandatory literal prefix can prove disjointness
                // even when the glob accepts arbitrary queries.
                if let Some(start) = source.strip_prefix('^')
                    && !flags.contains(['i', 'm'])
                    && !start.contains('|')
                {
                    let prefix = start
                        .split([
                            '.', '*', '+', '?', '(', ')', '[', ']', '{', '}', '^', '$', '\\',
                        ])
                        .next()
                        .unwrap_or("");
                    let fixed = pattern.split(['*', '{', '?']).next().unwrap_or("");
                    if !start[prefix.len()..].starts_with(['*', '?', '{'])
                        && !prefix.starts_with(fixed)
                        && !fixed.starts_with(prefix)
                    {
                        return false;
                    }
                }
                // A regex searches the whole URL. An arbitrary prefix or query can
                // contain its match even when every representative URL misses it.
                !query
                    || pattern.contains('*')
                    || source.contains('#')
                    || glob.samples().iter().any(|url| {
                        let base = url.split('?').next().unwrap_or(url);
                        regex.is_match(url) || glob.is_match(base) && regex.is_match(base)
                    })
            }
        }
    }

    /// URLs this matches, as wide as the pattern allows: `**` spans a `/`, a
    /// glob without `?` has a query, and each of `{a,b}` is there. None for
    /// a regex.
    pub(crate) fn samples(&self) -> Vec<String> {
        let Self::Glob { pattern, query, .. } = self else {
            return Vec::new();
        };
        let (start, rest) = match pattern.strip_prefix("**") {
            Some(rest) if rest.starts_with('/') => ("https://any.test", rest),
            Some(rest) => ("https://any.test/~~", rest),
            None => ("", pattern.as_str()),
        };
        let end = if *query { "" } else { "?~~" };
        // Not a name a target would write.
        alternatives(&rest.replace("**", "*/*").replace('*', "~~"))
            .0
            .into_iter()
            .map(|url| format!("{start}{url}{end}"))
            .collect()
    }

    pub(crate) fn label(&self) -> String {
        match self {
            Self::Glob { pattern, .. } => pattern.clone(),
            Self::Regex { source, flags, .. } => format!("/{source}/{flags}"),
        }
    }
}

/// `text` with each of its `{a,b}` groups written out, and whether that says
/// all of it: past [`MAX_ALTERNATIVES`] a group shows its first one only, and
/// a `*` that meets another at a group's edge would read as `**`.
fn alternatives(text: &str) -> (Vec<String>, bool) {
    const MAX_ALTERNATIVES: usize = 32;
    const EDGE: char = '\u{0}';
    let (mut texts, mut all) = (vec![String::new()], true);
    let mut rest = text;
    while let Some((before, group)) = rest.split_once('{') {
        let (group, after) = group.split_once('}').unwrap_or((group, ""));
        let mut each: Vec<&str> = group.split(',').collect();
        if texts.len() * each.len() > MAX_ALTERNATIVES {
            each.truncate(1);
            all = false;
        }
        texts = texts
            .iter()
            .flat_map(|text| {
                each.iter()
                    .map(move |one| format!("{text}{before}{EDGE}{one}{EDGE}"))
            })
            .collect();
        rest = after;
    }
    for text in &mut texts {
        text.push_str(rest);
        let parts: Vec<&str> = text.split(EDGE).filter(|part| !part.is_empty()).collect();
        all &= !parts
            .windows(2)
            .any(|pair| pair[0].ends_with('*') && pair[1].starts_with('*'));
        *text = parts.concat();
    }
    (texts, all)
}

/// Whether one URL may match both globs, without `{…}`: their paths compared
/// from the end, where a leading `**` takes whatever is left.
fn paths_meet(one: &str, other: &str) -> bool {
    let parts = |glob: &str| {
        let (path, query) = match glob.split_once('?') {
            Some((path, query)) => (path, Some(query.to_string())),
            None => (glob, None),
        };
        match path.strip_prefix("**") {
            Some(rest) => match rest.strip_prefix('/') {
                Some(rest) => (rest.to_string(), query, true),
                None => (format!("*{rest}"), query, true),
            },
            None => (path.to_string(), query, false),
        }
    };
    // A glob with a query matches the whole URL. Its wildcard can consume
    // the outer '?' in /checkout?next=/pay?mode=live.
    let reaches_query = |pattern: &str| {
        pattern
            .split_once('?')
            .is_some_and(|(path, _)| path.contains('*'))
    };
    if reaches_query(one) && !other.contains('?') || reaches_query(other) && !one.contains('?') {
        return true;
    }
    let (path, query, open) = parts(one);
    let (other_path, other_query, other_open) = parts(other);
    if let (Some(query), Some(other)) = (query, other_query)
        && query != other
        && !query.contains('*')
        && !other.contains('*')
    {
        return false;
    }
    let (mut names, mut others) = (path.rsplit('/'), other_path.rsplit('/'));
    loop {
        match (names.next(), others.next()) {
            (Some(name), Some(other)) if name.contains("**") || other.contains("**") => {
                return true;
            }
            (Some(name), Some(other)) => {
                let takes = |glob: &str, name: &str| {
                    UrlMatcher::glob(glob).is_ok_and(|glob| glob.is_match(name))
                };
                let meet = match (name.contains('*'), other.contains('*')) {
                    (true, true) => true,
                    (true, false) => takes(name, other),
                    (false, true) => takes(other, name),
                    (false, false) => name == other,
                };
                if !meet {
                    return false;
                }
            }
            (None, None) => return true,
            (None, Some(_)) => return open,
            (Some(_), None) => return other_open,
        }
    }
}

/// What another pattern must match to match all that `glob` does, for each of
/// its alternatives: characters no pattern writes in place of its wildcards,
/// `**` once with more `/` than a pattern asks for and once empty. `None` when
/// they are too many.
fn stand_ins(glob: &str) -> Option<Vec<[String; 2]>> {
    let long = ["\u{2}"; 8].join("/");
    let (globs, all) = alternatives(glob);
    all.then(|| {
        globs
            .iter()
            .map(|glob| {
                [long.as_str(), ""].map(|any| glob.replace("**", any).replace('*', "\u{1}"))
            })
            .collect()
    })
}

/// The text a regex without metacharacters looks for.
fn literal(source: &str) -> Option<String> {
    let mut text = String::new();
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => text.push(chars.next().filter(char::is_ascii_punctuation)?),
            '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' => {
                return None;
            }
            other => text.push(other),
        }
    }
    Some(text)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ResponseBody {
    Text(String),
    Binary(Vec<u8>),
}

impl ResponseBody {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Binary(bytes) => bytes.len(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fulfill {
    pub status: u16,
    pub status_text: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: Option<ResponseBody>,
    /// Milliseconds before the response resolves; at most [`MAX_DELAY_MS`].
    pub delay_ms: u32,
}

/// One item of an SSE answer, in stream order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SseStep {
    Event {
        event: Option<String>,
        data: String,
        id: Option<String>,
        retry: Option<u64>,
    },
    Comment(String),
    /// Pause the stream this many milliseconds.
    Delay(u32),
    /// Close the stream here, as a server dropping the connection would.
    Drop,
}

impl SseStep {
    /// The `text/event-stream` wire form of an event or comment.
    pub(crate) fn frame(&self) -> Option<String> {
        match self {
            Self::Event {
                event,
                data,
                id,
                retry,
            } => {
                let mut out = String::new();
                if let Some(event) = event {
                    out.push_str(&format!("event: {event}\n"));
                }
                if let Some(id) = id {
                    out.push_str(&format!("id: {id}\n"));
                }
                if let Some(retry) = retry {
                    out.push_str(&format!("retry: {retry}\n"));
                }
                for line in data.split('\n') {
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    out.push_str(&format!("data: {line}\n"));
                }
                out.push('\n');
                Some(out)
            }
            Self::Comment(text) => Some(
                text.split('\n')
                    .map(|line| format!(": {}\n", line.strip_suffix('\r').unwrap_or(line)))
                    .collect(),
            ),
            Self::Delay(_) | Self::Drop => None,
        }
    }
}

/// A `text/event-stream` answer. Without a trailing [`SseStep::Drop`] the
/// stream stays open after its last item, like a live server, until the
/// route is removed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SseAnswer {
    pub headers: Vec<(String, String)>,
    pub steps: Vec<SseStep>,
    /// Milliseconds before the response opens.
    pub delay_ms: u32,
    /// Held-request token while the stream stays open; 0 in a route spec.
    pub hold: u64,
}

impl SseAnswer {
    pub(crate) fn stays_open(&self) -> bool {
        !matches!(self.steps.last(), Some(SseStep::Drop))
    }
}

/// Transport failures a route can emulate. Only failures the `fetch` wrapper
/// reproduces faithfully belong here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AbortKind {
    /// `TypeError: fetch failed`, as for an unreachable host.
    Failed,
}

impl AbortKind {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RouteAction {
    Fulfill(Fulfill),
    /// Reject like a transport failure.
    Abort(AbortKind),
    Continue,
    /// Let the request reach the network, then apply this RFC 7396 JSON
    /// merge patch to the real response body.
    Patch(serde_json::Value),
    /// Never answer until the route is removed (the spec ends) or the run
    /// ends. `token` is 0 in a route spec; a decision carries the held
    /// request's own token.
    Hang {
        token: u64,
    },
    /// Answer with a `text/event-stream` built from these items.
    Sse(SseAnswer),
}

impl RouteAction {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Fulfill(_) | Self::Sse(_) => "fulfill",
            Self::Abort(_) => "abort",
            Self::Continue | Self::Patch(_) => "continue",
            Self::Hang { .. } => "hang",
        }
    }
}

/// RFC 7396 JSON merge patch: an object patch merges key by key (`null`
/// removes a key); anything else replaces the target.
pub(crate) fn merge_patch(target: &mut serde_json::Value, patch: &serde_json::Value) {
    let serde_json::Value::Object(fields) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = serde_json::Value::Object(serde_json::Map::new());
    }
    let Some(object) = target.as_object_mut() else {
        return;
    };
    for (key, value) in fields {
        if value.is_null() {
            object.remove(key);
        } else {
            merge_patch(
                object.entry(key.clone()).or_insert(serde_json::Value::Null),
                value,
            );
        }
    }
}

/// A request a `hang` route is holding.
#[derive(Debug)]
struct Held {
    token: u64,
    run_id: String,
    appid: String,
    route_id: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct RouteSpec {
    pub matcher: UrlMatcher,
    /// Upper-case method; `None` matches every method.
    pub method: Option<String>,
    /// Remaining matches before the route removes itself.
    pub times: Option<u32>,
    /// Answers in call order; the last one repeats. Never empty.
    pub answers: Vec<RouteAction>,
    /// Requests this route answered so far.
    pub served: usize,
    /// A scenario rule's `match.json`: the request body must match.
    pub body_match: Option<Matcher>,
    /// The scenario rule this route serves.
    pub origin: Option<RuleOrigin>,
}

/// Which rule of which installed scenario a route serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RuleOrigin {
    pub scenario: u64,
    /// 1-based rule index in the resolved scenario.
    pub index: usize,
}

impl RouteSpec {
    pub(crate) fn new(
        matcher: UrlMatcher,
        method: Option<String>,
        times: Option<u32>,
        answers: Vec<RouteAction>,
    ) -> Self {
        debug_assert!(!answers.is_empty());
        Self {
            matcher,
            method,
            times,
            answers,
            served: 0,
            body_match: None,
            origin: None,
        }
    }

    /// The answer for the next request, advancing the sequence.
    fn next_answer(&mut self) -> RouteAction {
        let index = self.served.min(self.answers.len().saturating_sub(1));
        self.served += 1;
        self.answers[index].clone()
    }
}

/// The route that answered a request, and how.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Decision {
    pub action: RouteAction,
    pub owner: String,
    pub route_id: u64,
    pub pattern: String,
    /// The scenario rule that answered, as `(rule index, "name:variant")`.
    pub rule: Option<(usize, String)>,
}

/// Scenario rules whose target a request hit but whose `match` it failed,
/// when nothing else answered it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NoMatch {
    /// Owners of the scenarios involved.
    pub owners: Vec<String>,
    /// `no rule matched POST … (2 rules for this target: rule 2 …; rule 3 …)`.
    pub message: String,
}

/// Calls one installed scenario keeps for `calls()` and `status`.
pub(crate) const MAX_SCENARIO_CALLS: usize = 200;

/// A request that reached an installed scenario: one of its rules answered,
/// or its targets matched and every `match` failed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScenarioCall {
    /// 1-based position among every call that reached the scenario; never
    /// reused, so it outlives the call's trim. Assigned by `push_call`.
    pub seq: u64,
    pub time_ms: u64,
    /// `http`, or `native`: then `url` is the route and `body` its input.
    pub kind: &'static str,
    pub method: String,
    /// As requested; redact before it leaves a test run.
    pub url: String,
    /// The request's JSON body, or its text when it is not JSON.
    pub body: Option<serde_json::Value>,
    /// The rule that answered; `None` when the request went on to the
    /// network.
    pub rule: Option<usize>,
    /// `fulfill`, `abort`, `continue`, `hang`, or `none`; `result` or `error` for `native`.
    pub action: &'static str,
    pub status: Option<u16>,
    /// `rule 2 (name:variant)` or `route <pattern>`; `None` for the network.
    pub answered_by: Option<String>,
    pub no_match: Option<String>,
}

/// What answered a request some scenario rules passed over.
struct Answered {
    /// The scenario whose rule answered, if one did.
    scenario: Option<u64>,
    by: String,
    action: &'static str,
    status: Option<u16>,
}

/// One rule of an installed scenario, for status and reports.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RuleSlot {
    pub shadowed_by: Option<usize>,
    pub times: Option<u64>,
    pub index: usize,
    /// `GET **/wifi/main`, `function orders.submit`.
    pub target: String,
    /// `http` or `function`.
    pub kind: &'static str,
    /// The route serving an `http` rule.
    pub route_id: Option<u64>,
    /// Requests it answered (`http` rules; the companion counts `function`).
    pub hits: u64,
}

/// A scenario installed by a dev session or a test run.
#[derive(Debug, Clone)]
pub(crate) struct InstalledScenario {
    pub preview: serde_json::Value,
    pub id: u64,
    pub owner: String,
    pub appid: String,
    pub name: Option<String>,
    pub variant: Option<String>,
    pub source: Option<String>,
    pub file_id: Option<String>,
    pub rules: Vec<RuleSlot>,
    pub installed_ms: u64,
    pub calls: VecDeque<ScenarioCall>,
    /// Every call that reached it, including those `calls` dropped.
    pub calls_total: u64,
    /// Its `function` rules are installed in the dev session's companion.
    pub companion: bool,
    /// Its `native` rules, served here.
    pub native: Vec<super::scenario::NativeRule>,
    /// The spec attempt of its run that installed it; `None` for the whole
    /// run (or a dev session).
    pub attempt: Option<u64>,
}

impl InstalledScenario {
    /// `name:variant`, the source (or `unnamed`) standing in for a name.
    pub(crate) fn label(&self) -> String {
        let name = self
            .name
            .as_deref()
            .or(self.source.as_deref())
            .unwrap_or("unnamed");
        match &self.variant {
            Some(variant) => format!("{name}:{variant}"),
            None => name.to_string(),
        }
    }

    fn push_call(&mut self, mut call: ScenarioCall) {
        if self.calls.len() >= MAX_SCENARIO_CALLS {
            self.calls.pop_front();
        }
        self.calls_total += 1;
        call.seq = self.calls_total;
        self.calls.push_back(call);
    }

    /// The highest `seq` trimmed from `calls`; 0 when none was.
    pub(crate) fn dropped_through(&self) -> u64 {
        self.calls_total - self.calls.len() as u64
    }

    pub(crate) fn route_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.rules.iter().filter_map(|rule| rule.route_id)
    }
}

/// Who answers a native call.
pub(crate) enum NativeDecision {
    Rule(super::scenario::NativeAnswer),
    Select(MockDecision),
}

/// Why a dev scenario stopped answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DevClearReason {
    /// `lxdev mock clear`.
    Cleared,
    /// Another `lxdev mock use`.
    Replaced,
    /// The dev bridge disconnected (the session ended, or a transient
    /// reconnect: dev scenarios fail closed).
    SessionEnded,
}

impl DevClearReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Cleared => "cleared",
            Self::Replaced => "replaced",
            Self::SessionEnded => "session_ended",
        }
    }
}

/// The last dev scenario that stopped answering, for `status`.
#[derive(Debug, Clone)]
pub(crate) struct ClearedDevScenario {
    pub scenario: InstalledScenario,
    pub reason: DevClearReason,
    pub cleared_ms: u64,
}

#[derive(Debug)]
struct Route {
    id: u64,
    run_id: String,
    appid: String,
    /// The spec attempt that installed it; `None` for the whole run.
    attempt: Option<u64>,
    spec: RouteSpec,
}

/// Why an install is refused once its run has ended.
const RUN_ENDED: &str = "the automation run that owns this driver has ended";

fn admit_while(run_active: impl FnOnce() -> bool) -> impl FnOnce() -> Result<Option<u64>, String> {
    move || {
        if run_active() {
            Ok(None)
        } else {
            Err(RUN_ENDED.to_string())
        }
    }
}

/// What the app sent, as far as the `fetch` wrapper can read it synchronously.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SentRequest {
    /// Lower-case names, in the order `Headers` iterates them.
    pub headers: Vec<(String, String)>,
    /// Text body, cut to [`MAX_REQUEST_BODY_BYTES`] on a UTF-8 boundary.
    pub body: Option<String>,
    pub body_truncated: bool,
}

impl SentRequest {
    /// Record `body`, cutting it to the byte limit. `overflow` reports that
    /// the caller already dropped bytes past the limit.
    pub(crate) fn new(
        headers: Vec<(String, String)>,
        body: Option<String>,
        overflow: bool,
    ) -> Self {
        let mut truncated = overflow;
        let body = body.map(|mut text| {
            if text.len() > MAX_REQUEST_BODY_BYTES {
                let mut end = MAX_REQUEST_BODY_BYTES;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
                truncated = true;
            }
            text
        });
        Self {
            headers,
            body,
            body_truncated: truncated,
        }
    }

    fn body_len(&self) -> usize {
        self.body.as_ref().map_or(0, String::len)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RequestEntry {
    /// Increasing across the process log and never reused: two requests in
    /// one millisecond still differ, and a trim leaves a visible gap.
    pub seq: u64,
    pub route_id: u64,
    pub pattern: String,
    pub method: String,
    pub url: String,
    /// `fulfill`, `abort`, `continue`, or `hang`.
    pub action: &'static str,
    pub status: Option<u16>,
    pub request: SentRequest,
    pub timestamp_ms: u64,
    run_id: String,
    appid: String,
}

/// Log entries of one route that the log's bounds dropped.
#[derive(Debug, Clone, PartialEq)]
struct Dropped {
    route_id: u64,
    run_id: String,
    appid: String,
    through: u64,
}

/// A route's log entries after some `seq`, and how far its dropped
/// entries reach.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RequestWindow {
    pub entries: Vec<RequestEntry>,
    /// The highest `seq` of a matching entry the log dropped; 0 when none.
    pub dropped_through: u64,
}

#[derive(Debug, Default)]
pub(crate) struct Registry {
    next_id: u64,
    routes: Vec<Route>,
    log: VecDeque<RequestEntry>,
    log_body_bytes: usize,
    /// The last `seq` given to a log entry.
    log_seq: u64,
    /// Per route, the highest `seq` of its entries the log's bounds
    /// dropped: a reader past that point knows it lost none.
    log_dropped: Vec<Dropped>,
    held: Vec<Held>,
    /// Host automation runs in progress. While any exists, dev-session
    /// routes stand aside and Logic `fetch` calls are logged.
    active_runs: Vec<String>,
    pub(crate) dev: Option<InstalledScenario>,
    /// Scenarios host runs installed (`t.scenario.use()`), one per run.
    pub(crate) run_scenarios: Vec<InstalledScenario>,
    pub(crate) scenario_pending: std::collections::BTreeSet<String>,
    pub(crate) dev_scenario_generation: u64,
    /// The dev scenario cleared last, and why.
    pub(crate) dev_cleared: Option<ClearedDevScenario>,
    pub(crate) calls: CallLog,
    /// Contract captures of host runs (`captureResponses()`).
    pub(crate) captures: Captures,
    /// Every lxapp's `mocks/` handlers and the mock selection.
    pub(crate) mocks: Mocks,
}

impl Registry {
    /// Install a route for `appid` owned by `run_id`. `run_active` is checked
    /// under the table lock, so a run that finalizes concurrently either sees
    /// this route in its `clear_run` or rejects it here.
    #[cfg(test)]
    pub(crate) fn install(
        &mut self,
        run_id: &str,
        appid: &str,
        spec: RouteSpec,
        run_active: impl FnOnce() -> bool,
    ) -> Result<u64, String> {
        self.install_admitted(run_id, appid, spec, admit_while(run_active))
    }

    /// [`Self::install`] for the attempt `admit` names; refused when it
    /// refuses. Checked under the table lock like `run_active`.
    pub(crate) fn install_admitted(
        &mut self,
        run_id: &str,
        appid: &str,
        spec: RouteSpec,
        admit: impl FnOnce() -> Result<Option<u64>, String>,
    ) -> Result<u64, String> {
        let attempt = admit()?;
        self.next_id += 1;
        let id = self.next_id;
        self.routes.push(Route {
            id,
            run_id: run_id.to_string(),
            appid: appid.to_string(),
            attempt,
            spec,
        });
        Ok(id)
    }

    /// Install `specs` together, all or none. The first spec answers before
    /// later ones, so they are installed newest-last in reverse order.
    /// Returns `(id, pattern)` in `specs` order.
    pub(crate) fn install_all(
        &mut self,
        run_id: &str,
        appid: &str,
        specs: Vec<RouteSpec>,
        attempt: Option<u64>,
    ) -> Vec<(u64, String)> {
        let mut installed = Vec::with_capacity(specs.len());
        for spec in specs.into_iter().rev() {
            self.next_id += 1;
            installed.push((self.next_id, spec.matcher.label()));
            self.routes.push(Route {
                id: self.next_id,
                run_id: run_id.to_string(),
                appid: appid.to_string(),
                attempt,
                spec,
            });
        }
        installed.reverse();
        installed
    }

    /// Install a resolved scenario for `owner` and `appid`, replacing the
    /// scenario that owner installed before, even for another app. All or nothing.
    /// `routes` are `(rule index, spec)` of its `http` rules in precedence
    /// order; `rules` lists every rule. Returns the installed scenario.
    pub(crate) fn install_scenario(
        &mut self,
        owner: &str,
        appid: &str,
        installed: InstalledScenario,
        routes: Vec<(usize, RouteSpec)>,
        run_active: impl FnOnce() -> bool,
    ) -> Result<InstalledScenario, String> {
        self.install_scenario_admitted(owner, appid, installed, routes, admit_while(run_active))
    }

    /// [`Self::install_scenario`] for the attempt `admit` names.
    pub(crate) fn install_scenario_admitted(
        &mut self,
        owner: &str,
        appid: &str,
        mut installed: InstalledScenario,
        routes: Vec<(usize, RouteSpec)>,
        admit: impl FnOnce() -> Result<Option<u64>, String>,
    ) -> Result<InstalledScenario, String> {
        let attempt = admit()?;
        self.next_id += 1;
        installed.id = self.next_id;
        installed.owner = owner.to_string();
        installed.appid = appid.to_string();
        installed.attempt = attempt;
        let (indexes, mut specs): (Vec<usize>, Vec<RouteSpec>) = routes.into_iter().unzip();
        for (spec, index) in specs.iter_mut().zip(&indexes) {
            spec.origin = Some(RuleOrigin {
                scenario: installed.id,
                index: *index,
            });
        }
        let ids = self.install_all(owner, appid, specs, attempt);
        for (index, (id, _)) in indexes.iter().zip(ids) {
            if let Some(slot) = installed.rules.iter_mut().find(|slot| slot.index == *index) {
                slot.route_id = Some(id);
            }
        }
        if owner != DEV_SESSION_OWNER {
            let previous_apps: Vec<_> = self
                .run_scenarios
                .iter()
                .filter(|scenario| scenario.owner == owner)
                .map(|scenario| scenario.appid.clone())
                .collect();
            for previous_app in previous_apps {
                self.remove_run_scenario(owner, &previous_app);
            }
            self.run_scenarios.push(installed.clone());
            self.scenario_pending.remove(owner);
        }
        Ok(installed)
    }

    /// Remove the scenario `owner` installed for `appid` in a run, and its
    /// routes. Returns it.
    pub(crate) fn remove_run_scenario(
        &mut self,
        owner: &str,
        appid: &str,
    ) -> Option<InstalledScenario> {
        let position = self
            .run_scenarios
            .iter()
            .position(|scenario| scenario.owner == owner && scenario.appid == appid)?;
        let scenario = self.run_scenarios.remove(position);
        for id in scenario.route_ids() {
            self.remove(owner, id);
        }
        Some(scenario)
    }

    /// The installed scenario with this id, dev or run.
    pub(crate) fn scenario(&self, id: u64) -> Option<&InstalledScenario> {
        self.dev
            .iter()
            .chain(self.run_scenarios.iter())
            .find(|scenario| scenario.id == id)
    }

    fn scenario_mut(&mut self, id: u64) -> Option<&mut InstalledScenario> {
        self.dev
            .iter_mut()
            .chain(self.run_scenarios.iter_mut())
            .find(|scenario| scenario.id == id)
    }

    /// Open a call-log entry for a Logic request when a run, a dev scenario
    /// or mocks watch it: `(id, contract)`, `contract` when a run captures
    /// the app's `fetch` responses.
    pub(crate) fn observe(
        &mut self,
        appid: &str,
        kind: &'static str,
        method: &str,
        url: &str,
    ) -> Option<(u64, bool)> {
        if super::left_alone(appid) {
            return None;
        }
        let contract = kind == "fetch" && self.captures.capturing(appid);
        // A dev scenario is logged too, so `lxdev network status` can say
        // who answered each call.
        if !contract
            && self.routes.is_empty()
            && self.active_runs.is_empty()
            && self.dev.is_none()
            && self.mocks.sets.is_empty()
            && self.mocks.selection.owners().is_empty()
        {
            return None;
        }
        let id = self.calls.begin(appid, kind, method, url, contract);
        if contract && let Some(call) = self.calls.find(id) {
            call.contract_owner = self.captures.owner(appid);
        }
        Some((id, contract))
    }

    /// Close a call-log entry and hand its response to the contract capture
    /// that wants it. Settling twice is a no-op.
    pub(crate) fn settle(&mut self, id: u64, settled: Settled) {
        let Some(call) = self.calls.settle(id, &settled) else {
            return;
        };
        if let Some(observed) = Observed::settled(&call, &settled) {
            self.captures
                .record_owned(&call.appid, call.contract_owner.as_ref(), observed);
        }
    }

    /// Remove a route and release the requests it holds — also after the
    /// route already expired through `times`.
    pub(crate) fn remove(&mut self, run_id: &str, id: u64) -> bool {
        self.held
            .retain(|held| !(held.run_id == run_id && held.route_id == id));
        let before = self.routes.len();
        self.routes
            .retain(|route| !(route.id == id && route.run_id == run_id));
        self.routes.len() != before
    }

    pub(crate) fn remove_app(&mut self, run_id: &str, appid: &str) -> usize {
        self.held
            .retain(|held| !(held.run_id == run_id && held.appid == appid));
        let before = self.routes.len();
        self.routes
            .retain(|route| !(route.run_id == run_id && route.appid == appid));
        before - self.routes.len()
    }

    /// Remove what attempt `attempt` of `run_id` installed: its routes and
    /// scenarios (with their routes). Returns how many routes outside a
    /// scenario, and the scenarios.
    pub(crate) fn reclaim_attempt(
        &mut self,
        run_id: &str,
        attempt: u64,
    ) -> (usize, Vec<InstalledScenario>) {
        let mut scenarios = Vec::new();
        let mut index = 0;
        while index < self.run_scenarios.len() {
            let scenario = &self.run_scenarios[index];
            if scenario.owner == run_id && scenario.attempt == Some(attempt) {
                let scenario = self.run_scenarios.remove(index);
                for id in scenario.route_ids() {
                    self.remove(run_id, id);
                }
                scenarios.push(scenario);
            } else {
                index += 1;
            }
        }
        let theirs: Vec<u64> = self
            .routes
            .iter()
            .filter(|route| route.run_id == run_id && route.attempt == Some(attempt))
            .map(|route| route.id)
            .collect();
        for id in &theirs {
            self.remove(run_id, *id);
        }
        (theirs.len(), scenarios)
    }

    /// A host automation run started: its Logic `fetch` calls are logged
    /// and dev-session routes stand aside until it ends.
    pub(crate) fn begin_run(&mut self, run_id: &str) {
        if !self.active_runs.iter().any(|run| run == run_id) {
            self.active_runs.push(run_id.to_string());
        }
    }

    pub(crate) fn runs_active(&self) -> bool {
        !self.active_runs.is_empty()
    }

    /// Drop every route and log entry a run owns, and end it.
    pub(crate) fn clear_run(&mut self, run_id: &str) {
        self.scenario_pending.remove(run_id);
        self.active_runs.retain(|run| run != run_id);
        if run_id == DEV_SESSION_OWNER {
            self.dev = None;
        }
        self.run_scenarios
            .retain(|scenario| scenario.owner != run_id);
        self.mocks
            .selection
            .drop_owner(&lingxia_control_protocol::mock::MockOwner::Run(
                run_id.to_string(),
            ));
        self.held.retain(|held| held.run_id != run_id);
        self.routes.retain(|route| route.run_id != run_id);
        self.log.retain(|entry| entry.run_id != run_id);
        self.log_dropped.retain(|dropped| dropped.run_id != run_id);
        self.log_body_bytes = self.log.iter().map(|entry| entry.request.body_len()).sum();
        let captured_apps = self.captures.apps_in_run(run_id);
        self.captures.clear_run(run_id);
        self.calls.clear_contract_run(run_id);
        for appid in captured_apps {
            if !self.captures.capturing(&appid) {
                self.calls.clear_contract_status(&appid);
            }
        }
    }

    /// Remove the dev scenario's routes, remembering why. Returns the
    /// scenario that was installed.
    pub(crate) fn end_dev_scenario(
        &mut self,
        reason: DevClearReason,
        now_ms: u64,
    ) -> Option<InstalledScenario> {
        let dev = self.dev.clone();
        self.clear_run(DEV_SESSION_OWNER);
        if let Some(scenario) = &dev {
            self.dev_cleared = Some(ClearedDevScenario {
                scenario: scenario.clone(),
                reason,
                cleared_ms: now_ms,
            });
        }
        dev
    }

    /// [`Self::decide_route`] without call observation.
    #[cfg(test)]
    pub(crate) fn decide(
        &mut self,
        appid: &str,
        method: &str,
        url: &str,
        request: impl FnOnce() -> SentRequest,
        allowed: impl FnOnce() -> bool,
    ) -> Option<RouteAction> {
        self.decide_route(appid, method, url, request, allowed, 0)
            .0
            .map(|decision| decision.action)
    }

    /// The route answering a request, and how. The most recently installed
    /// matching route wins; a scenario's rules were installed so its first
    /// rule is the most recent; a route whose `match.json` the body fails is
    /// passed over. A sequence advances by one answer. `allowed` reports
    /// whether the app's network policy admits the URL: a fulfillment never
    /// answers a request the real `fetch` would have refused. `call` is the
    /// [`CallLog`] id of the request, or 0 when it is not observed.
    ///
    /// The second value explains a request that hit scenario rules' targets
    /// but none of their `match`es, when nothing else answered it.
    pub(crate) fn decide_route(
        &mut self,
        appid: &str,
        method: &str,
        url: &str,
        request: impl FnOnce() -> SentRequest,
        allowed: impl FnOnce() -> bool,
        call: u64,
    ) -> (Option<Decision>, Option<NoMatch>) {
        // A test run is never steered by a scenario a developer left on.
        let dev_aside = !self.active_runs.is_empty();
        let mut request = Some(request);
        let mut sent: Option<SentRequest> = None;
        let mut body: Option<Result<serde_json::Value, String>> = None;
        // `(scenario, rule, reason)` of routes whose target matched but whose
        // `match` did not.
        let mut misses: Vec<(u64, usize, String)> = Vec::new();
        let mut chosen = None;
        for index in (0..self.routes.len()).rev() {
            let route = &self.routes[index];
            let targeted = route.appid == appid
                && !(dev_aside && route.run_id == DEV_SESSION_OWNER)
                && route
                    .spec
                    .method
                    .as_deref()
                    .is_none_or(|expected| expected.eq_ignore_ascii_case(method))
                && route.spec.matcher.is_match(url);
            if !targeted {
                continue;
            }
            if let Some(matcher) = &route.spec.body_match {
                let sent = sent.get_or_insert_with(|| {
                    request
                        .take()
                        .map_or_else(SentRequest::default, |read| read())
                });
                let body = body.get_or_insert_with(|| request_json(sent));
                let outcome = match body {
                    Ok(json) => matcher.check(json, "match.json").map_err(|m| m.to_string()),
                    Err(reason) => Err(format!("match.json: {reason}")),
                };
                if let Err(reason) = outcome {
                    if let Some(origin) = route.spec.origin {
                        misses.push((origin.scenario, origin.index, reason));
                    }
                    continue;
                }
            }
            chosen = Some(index);
            break;
        }
        let mut sent = move || {
            sent.take()
                .or_else(|| request.take().map(|read| read()))
                .unwrap_or_default()
        };
        let Some(index) = chosen else {
            let no_match = self.record_misses(method, url, &misses, &mut sent, None, call);
            return (None, no_match);
        };
        let route = &mut self.routes[index];
        let mut action = super::scenario::render_action(&route.spec.next_answer(), now_ms());
        // Neither an answer nor a stall may stand in for a host the real
        // `fetch` would refuse.
        if matches!(
            action,
            RouteAction::Fulfill(_) | RouteAction::Hang { .. } | RouteAction::Sse(_)
        ) && !allowed()
        {
            action = RouteAction::Continue;
        }
        let hold = match &mut action {
            RouteAction::Hang { token } => Some(token),
            RouteAction::Sse(sse) if sse.stays_open() => Some(&mut sse.hold),
            _ => None,
        };
        if let Some(token) = hold {
            self.next_id += 1;
            *token = self.next_id;
            self.held.push(Held {
                token: *token,
                run_id: route.run_id.clone(),
                appid: route.appid.clone(),
                route_id: route.id,
            });
        }
        let status = match &action {
            RouteAction::Fulfill(fulfill) => Some(fulfill.status),
            RouteAction::Sse(_) => Some(200),
            _ => None,
        };
        let request = sent();
        let origin = route.spec.origin;
        let mut entry = RequestEntry {
            seq: 0,
            route_id: route.id,
            pattern: route.spec.matcher.label(),
            method: method.to_ascii_uppercase(),
            url: url.to_string(),
            action: action.kind(),
            status,
            request: request.clone(),
            timestamp_ms: now_ms(),
            run_id: route.run_id.clone(),
            appid: route.appid.clone(),
        };
        let mut decision = Decision {
            action: action.clone(),
            owner: route.run_id.clone(),
            route_id: route.id,
            pattern: entry.pattern.clone(),
            rule: None,
        };
        if let Some(times) = route.spec.times.as_mut() {
            *times = times.saturating_sub(1);
            if *times == 0 {
                self.routes.remove(index);
            }
        }
        if let Some(origin) = origin
            && let Some(scenario) = self.scenario_mut(origin.scenario)
        {
            if let Some(slot) = scenario
                .rules
                .iter_mut()
                .find(|slot| slot.index == origin.index)
            {
                slot.hits += 1;
            }
            decision.rule = Some((origin.index, scenario.label()));
            scenario.push_call(ScenarioCall {
                seq: 0,
                time_ms: entry.timestamp_ms,
                kind: "http",
                method: entry.method.clone(),
                url: url.to_string(),
                body: request_value(&request),
                rule: Some(origin.index),
                action: entry.action,
                status,
                answered_by: decision
                    .rule
                    .as_ref()
                    .map(|(index, label)| format!("rule {index} ({label})")),
                no_match: None,
            });
        }
        // Rules of other scenarios that this request passed over.
        let answered = Answered {
            scenario: origin.map(|origin| origin.scenario),
            by: match &decision.rule {
                Some((index, label)) => format!("rule {index} ({label})"),
                None => format!("route {}", decision.pattern),
            },
            action: entry.action,
            status,
        };
        let mut request_again = || request.clone();
        let no_match = self.record_misses(
            method,
            url,
            &misses,
            &mut request_again,
            Some(answered),
            call,
        );
        if call != 0
            && let Some(observed) = self.calls.routed(call, &decision)
            && let RouteAction::Fulfill(fulfill) = &decision.action
        {
            // The route's answer is known here; the wrapper need not read it.
            let content_type = fulfill
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                .map(|(_, value)| value.as_str());
            let body = match &fulfill.body {
                Some(ResponseBody::Text(text)) => Some(text.as_str()),
                _ => None,
            };
            self.captures.record_owned(
                &observed.appid,
                observed.contract_owner.as_ref(),
                Observed {
                    method: &observed.method,
                    url: &observed.raw_url,
                    source: Source::Route,
                    pattern: Some(decision.pattern.clone()),
                    status: fulfill.status,
                    content_type,
                    body,
                    body_truncated: false,
                },
            );
        }
        let body_len = entry.request.body_len();
        while self.log.len() >= MAX_LOG_ENTRIES
            || (!self.log.is_empty() && self.log_body_bytes + body_len > MAX_LOG_BODY_BYTES)
        {
            if let Some(old) = self.log.pop_front() {
                self.log_body_bytes -= old.request.body_len();
                self.note_dropped(old);
            }
        }
        self.log_body_bytes += body_len;
        self.log_seq += 1;
        entry.seq = self.log_seq;
        self.log.push_back(entry);
        (Some(decision), no_match)
    }

    /// Note, in each scenario whose rules a request passed over, that none of
    /// them matched, and what answered it instead (`None`: the network). A
    /// scenario whose own rule answered is not told its earlier rules
    /// missed. Returns the diagnostic when no scenario rule answered.
    fn record_misses(
        &mut self,
        method: &str,
        url: &str,
        misses: &[(u64, usize, String)],
        request: &mut dyn FnMut() -> SentRequest,
        answered: Option<Answered>,
        call: u64,
    ) -> Option<NoMatch> {
        if misses.is_empty() {
            return None;
        }
        let method = method.to_ascii_uppercase();
        let mut scenarios: Vec<u64> = misses.iter().map(|(id, _, _)| *id).collect();
        scenarios.sort_unstable();
        scenarios.dedup();
        let mut ordered: Vec<&(u64, usize, String)> = misses.iter().collect();
        ordered.sort_by_key(|(id, index, _)| (*id, *index));
        let message = |rules: &[&(u64, usize, String)]| {
            format!(
                "no rule matched {method} {} ({} rule{} for this target: {})",
                super::capture::redact_url(url, super::capture::REDACTED),
                rules.len(),
                if rules.len() == 1 { "" } else { "s" },
                rules
                    .iter()
                    .map(|(_, index, reason)| format!("rule {index} {reason}"))
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        };
        let body = request_value(&request());
        let mut owners = Vec::new();
        let answered_by = answered.as_ref().and_then(|answered| answered.scenario);
        for id in scenarios.into_iter().filter(|id| Some(*id) != answered_by) {
            let rules: Vec<&(u64, usize, String)> = ordered
                .iter()
                .copied()
                .filter(|(scenario, _, _)| *scenario == id)
                .collect();
            let text = message(&rules);
            if let Some(scenario) = self.scenario_mut(id) {
                owners.push(scenario.owner.clone());
                scenario.push_call(ScenarioCall {
                    seq: 0,
                    time_ms: now_ms(),
                    kind: "http",
                    method: method.clone(),
                    url: url.to_string(),
                    body: body.clone(),
                    rule: None,
                    action: answered.as_ref().map_or("none", |answered| answered.action),
                    status: answered.as_ref().and_then(|answered| answered.status),
                    answered_by: answered.as_ref().map(|answered| answered.by.clone()),
                    no_match: Some(text),
                });
            }
        }
        if answered_by.is_some() || owners.is_empty() {
            return None;
        }
        let text = message(&ordered);
        if call != 0
            && let Some(observed) = self.calls.find(call)
        {
            observed.no_match = Some(text.clone());
        }
        Some(NoMatch {
            owners,
            message: text,
        })
    }

    /// A scenario change has paused calls until it commits.
    fn scenario_blocked(&self) -> bool {
        if self.active_runs.is_empty() {
            self.scenario_pending.contains(DEV_SESSION_OWNER)
        } else {
            self.active_runs
                .iter()
                .any(|owner| self.scenario_pending.contains(owner))
        }
    }

    /// [`Self::decide_route`], then the mock selection when no route or
    /// rule answered (or one passed the call on with `continue` or
    /// `patchJson`) and the app's policy admits the URL.
    pub(crate) fn decide_call(
        &mut self,
        appid: &str,
        method: &str,
        url: &str,
        request: impl FnOnce() -> SentRequest,
        allowed: impl Fn() -> bool,
        call: u64,
    ) -> (Option<Decision>, Option<NoMatch>, MockDecision) {
        if super::left_alone(appid) {
            return (None, None, MockDecision::Real);
        }
        if self.scenario_blocked() {
            return (None, None, MockDecision::Unhandled {
                detail: "scenario transition has not committed; clear or reinstall the scenario before making requests".into(),
                first: false,
            });
        }
        let (decision, no_match) = self.decide_route(appid, method, url, request, &allowed, call);
        let passes = decision.as_ref().is_none_or(|decision| {
            matches!(
                decision.action,
                RouteAction::Continue | RouteAction::Patch(_)
            )
        });
        let next = if passes && allowed() {
            self.decide_mock(appid, method, url, call)
        } else {
            MockDecision::Real
        };
        // Scenario rules this request passed over noted the real backend as
        // what answered; a mock handler did.
        if let (Some(no_match), MockDecision::Mock { key }) = (&no_match, &next) {
            let method = method.to_ascii_uppercase();
            let by = format!("mock ({key})");
            for scenario in self.dev.iter_mut().chain(self.run_scenarios.iter_mut()) {
                if !no_match.owners.contains(&scenario.owner) {
                    continue;
                }
                if let Some(last) = scenario.calls.back_mut()
                    && last.answered_by.is_none()
                    && last.method == method
                    && last.url == url
                {
                    last.answered_by = Some(by.clone());
                }
            }
        }
        (decision, no_match, next)
    }

    /// Who answers a native route call of `appid`: a scenario's `native` rule, else the
    /// mock selection. Blocked while a scenario change has not committed, like a request.
    pub(crate) fn decide_native(
        &mut self,
        appid: &str,
        route: &str,
        input: Option<&str>,
    ) -> NativeDecision {
        if super::left_alone(appid) {
            return NativeDecision::Select(MockDecision::Real);
        }
        if self.scenario_blocked() {
            return NativeDecision::Select(MockDecision::Unhandled {
                detail: "scenario transition has not committed; clear or reinstall the scenario \
                         before calling native routes"
                    .into(),
                first: false,
            });
        }
        if let Some(answer) = self.native_rule(appid, route, input) {
            return NativeDecision::Rule(answer);
        }
        NativeDecision::Select(self.mocks.decide_call(appid, Call::Native { route }).0)
    }

    /// The first `native` rule that answers this call; a test run's scenario before a dev one,
    /// which stands aside while a run is active.
    fn native_rule(
        &mut self,
        appid: &str,
        route: &str,
        input: Option<&str>,
    ) -> Option<super::scenario::NativeAnswer> {
        let dev_aside = !self.active_runs.is_empty();
        let mut parsed: Option<serde_json::Value> = None;
        let scenarios = self
            .run_scenarios
            .iter_mut()
            .chain(self.dev.iter_mut().filter(|_| !dev_aside));
        for scenario in scenarios.filter(|scenario| scenario.appid == appid) {
            let found = scenario.native.iter().position(|rule| {
                lingxia_control_protocol::mock::native_route_matches(&rule.route, route)
                    && rule.input.as_ref().is_none_or(|matcher| {
                        let input = parsed.get_or_insert_with(|| {
                            input
                                .and_then(|input| serde_json::from_str(input).ok())
                                .unwrap_or(serde_json::Value::Null)
                        });
                        matcher.check(input, "match.input").is_ok()
                    })
            });
            let Some(position) = found else {
                continue;
            };
            let rule = &mut scenario.native[position];
            let index = rule.index;
            let answer = rule.next_answer(now_ms());
            let retired = rule.times.as_mut().is_some_and(|times| {
                *times = times.saturating_sub(1);
                *times == 0
            });
            if retired {
                scenario.native.remove(position);
            }
            if let Some(slot) = scenario.rules.iter_mut().find(|slot| slot.index == index) {
                slot.hits += 1;
            }
            let answered_by = format!("rule {index} ({})", scenario.label());
            scenario.push_call(ScenarioCall {
                seq: 0,
                time_ms: now_ms(),
                kind: "native",
                method: String::new(),
                url: route.to_string(),
                body: input.map(|input| {
                    serde_json::from_str(input)
                        .unwrap_or_else(|_| serde_json::Value::String(input.to_string()))
                }),
                rule: Some(index),
                action: if answer.outcome.is_ok() {
                    "result"
                } else {
                    "error"
                },
                status: None,
                answered_by: Some(answered_by),
                no_match: None,
            });
            return Some(answer);
        }
        None
    }

    /// Who answers a call no route or rule answered (or one they passed on
    /// with `continue`): the mock selection. Notes the answer on call
    /// `call`. Consult it only for a URL the app's policy admits.
    pub(crate) fn decide_mock(
        &mut self,
        appid: &str,
        method: &str,
        url: &str,
        call: u64,
    ) -> MockDecision {
        let (decision, layer) = self.mocks.decide(appid, method, url);
        if call != 0
            && let Some(observed) = self.calls.find(call)
        {
            observed.selection = layer;
            match &decision {
                MockDecision::Mock { key } => {
                    observed.mock = Some(key.clone());
                }
                MockDecision::Unhandled { .. } => {
                    observed.unhandled = true;
                    observed.contract = false;
                }
                MockDecision::Real => {}
            }
        }
        decision
    }

    /// A handler of `key` answered call `call` with `action`: `continue`
    /// hands it to the real backend, and a contract capture keeps a
    /// fulfilled answer here, where its body is known.
    pub(crate) fn mock_answered(&mut self, call: u64, key: &str, action: &RouteAction) {
        if call == 0 {
            return;
        }
        let Some(observed) = self.calls.find(call) else {
            return;
        };
        if matches!(action, RouteAction::Continue) {
            observed.mock = None;
            return;
        }
        if matches!(action, RouteAction::Patch(_)) {
            return;
        }
        let contract = std::mem::take(&mut observed.contract);
        let (appid, method, url) = (
            observed.appid.clone(),
            observed.method.clone(),
            observed.raw_url.clone(),
        );
        if let (true, RouteAction::Fulfill(fulfill)) = (contract, action) {
            let content_type = fulfill
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                .map(|(_, value)| value.as_str());
            let body = match &fulfill.body {
                Some(ResponseBody::Text(text)) => Some(text.as_str()),
                _ => None,
            };
            self.captures.record_owned(
                &appid,
                observed.contract_owner.as_ref(),
                Observed {
                    method: &method,
                    url: &url,
                    source: Source::Mock,
                    pattern: Some(key.to_string()),
                    status: fulfill.status,
                    content_type,
                    body,
                    body_truncated: false,
                },
            );
        }
    }

    /// Hold a request a mock answer keeps open (`hang`, an SSE stream
    /// without `drop`) until the app's mocks reload or reset. Returns the
    /// token.
    pub(crate) fn hold_for_mock(&mut self, appid: &str) -> u64 {
        self.next_id += 1;
        self.held.push(Held {
            token: self.next_id,
            run_id: MOCK_HOLDER.to_string(),
            appid: appid.to_string(),
            route_id: 0,
        });
        self.next_id
    }

    /// Release what mock answers hold open for `appid` (every app when
    /// `None`).
    pub(crate) fn release_mock_holds(&mut self, appid: Option<&str>) {
        self.held.retain(|held| {
            !(held.run_id == MOCK_HOLDER && appid.is_none_or(|appid| held.appid == appid))
        });
    }

    /// Whether a `hang` route still holds the request behind `token`.
    pub(crate) fn holds(&self, token: u64) -> bool {
        self.held.iter().any(|held| held.token == token)
    }

    pub(crate) fn requests(&self, run_id: &str, appid: &str) -> Vec<RequestEntry> {
        self.log
            .iter()
            .filter(|entry| entry.run_id == run_id && entry.appid == appid)
            .cloned()
            .collect()
    }

    /// Entries of `run_id`'s routes for `appid` (one route, or all) with a
    /// `seq` above `after`, and how far that route's dropped entries reach.
    pub(crate) fn requests_after(
        &self,
        run_id: &str,
        appid: &str,
        route: Option<u64>,
        after: u64,
    ) -> RequestWindow {
        let mine = |id: u64, run: &str, app: &str| {
            run == run_id && app == appid && route.is_none_or(|route| route == id)
        };
        RequestWindow {
            entries: self
                .log
                .iter()
                .filter(|entry| {
                    entry.seq > after && mine(entry.route_id, &entry.run_id, &entry.appid)
                })
                .cloned()
                .collect(),
            dropped_through: self
                .log_dropped
                .iter()
                .filter(|dropped| mine(dropped.route_id, &dropped.run_id, &dropped.appid))
                .map(|dropped| dropped.through)
                .max()
                .unwrap_or(0),
        }
    }

    fn note_dropped(&mut self, entry: RequestEntry) {
        match self
            .log_dropped
            .iter_mut()
            .find(|dropped| dropped.route_id == entry.route_id)
        {
            Some(dropped) => dropped.through = entry.seq,
            None => self.log_dropped.push(Dropped {
                route_id: entry.route_id,
                run_id: entry.run_id,
                appid: entry.appid,
                through: entry.seq,
            }),
        }
    }

    /// Route ids of `owner` still installed, with the answers left in
    /// their `times` budget.
    pub(crate) fn remaining(&self, owner: &str, id: u64) -> Option<Option<u32>> {
        self.routes
            .iter()
            .find(|route| route.run_id == owner && route.id == id)
            .map(|route| route.spec.times)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.routes.len()
    }

    /// What keeps the Logic `fetch` wrapper off its fast path.
    fn watched(&self) -> usize {
        self.routes.len()
            + self.active_runs.len()
            + self.captures.len()
            + self.mocks.sets.len()
            + usize::from(!self.mocks.selection.owners().is_empty())
            + self.scenario_pending.len()
    }
}

/// The request body as JSON for `match.json`.
fn request_json(sent: &SentRequest) -> Result<serde_json::Value, String> {
    let Some(text) = sent.body.as_deref() else {
        return Err("the request has no body".into());
    };
    serde_json::from_str(text).map_err(|_| {
        if sent.body_truncated {
            "the request body is larger than the part a rule can read".to_string()
        } else {
            "the request body is not JSON".to_string()
        }
    })
}

/// The request body for a scenario's calls: JSON when it parses.
fn request_value(sent: &SentRequest) -> Option<serde_json::Value> {
    let text = sent.body.as_deref()?;
    Some(serde_json::from_str(text).unwrap_or_else(|_| serde_json::Value::String(text.to_string())))
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

static ROUTES: Mutex<Registry> = Mutex::new(Registry {
    next_id: 0,
    routes: Vec::new(),
    log: VecDeque::new(),
    log_body_bytes: 0,
    log_seq: 0,
    log_dropped: Vec::new(),
    held: Vec::new(),
    active_runs: Vec::new(),
    dev: None,
    run_scenarios: Vec::new(),
    scenario_pending: std::collections::BTreeSet::new(),
    dev_scenario_generation: 0,
    dev_cleared: None,
    calls: CallLog::new(),
    captures: Captures::new(),
    mocks: Mocks::new(),
});
/// Installed routes plus active runs and captures, mirrored outside the
/// lock so Logic `fetch` pays one atomic load when nothing watches it.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// Run `f` against the process route table, keeping [`ACTIVE`] in sync.
pub(crate) fn with_registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let mut guard: MutexGuard<'_, Registry> = ROUTES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let result = f(&mut guard);
    ACTIVE.store(guard.watched(), Ordering::Release);
    result
}

pub(crate) fn any_active() -> bool {
    ACTIVE.load(Ordering::Acquire) != 0
}

/// Whether a host automation run is active.
pub(crate) fn runs_active() -> bool {
    with_registry(|routes| routes.runs_active())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fulfill(status: u16) -> RouteAction {
        RouteAction::Fulfill(Fulfill {
            status,
            status_text: None,
            headers: Vec::new(),
            body: Some(ResponseBody::Text("{}".into())),
            delay_ms: 0,
        })
    }

    fn spec(matcher: UrlMatcher, method: Option<&str>, action: RouteAction) -> RouteSpec {
        RouteSpec::new(matcher, method.map(str::to_string), None, vec![action])
    }

    fn mocked(registry: &mut Registry, mode: &str) {
        registry
            .mocks
            .load(
                "app",
                "({})",
                &["GET **/devices/*".to_string()],
                Some(&serde_json::json!({ "mock": mode })),
            )
            .unwrap();
    }

    #[test]
    fn the_registered_plugin_owner_reaches_the_real_backend() {
        let owner = crate::tests::registered_owner();
        let url = "https://h/devices/1";
        let mut routes = Registry::default();
        routes.mocks.selection.replace(
            lingxia_control_protocol::mock::MockOwner::Baseline,
            vec![lingxia_control_protocol::mock::MockEntry::Whole(
                lingxia_control_protocol::mock::MockMode::All,
            )],
        );
        let mut ask = |appid: &str| {
            let call = routes.observe(appid, "fetch", "GET", url);
            let (rule, _, next) =
                routes.decide_call(appid, "GET", url, SentRequest::default, || true, 0);
            assert!(rule.is_none());
            (call.is_some(), next)
        };
        assert!(matches!(ask("app"), (true, MockDecision::Unhandled { .. })));
        assert_eq!(ask(owner), (false, MockDecision::Real));

        // A scenario that has not committed holds every other lxapp's calls.
        routes.scenario_pending.insert(DEV_SESSION_OWNER.into());
        let native = |routes: &mut Registry, appid| routes.decide_native(appid, "notes.list", None);
        assert!(matches!(
            native(&mut routes, "app"),
            NativeDecision::Select(MockDecision::Unhandled { .. })
        ));
        assert!(matches!(
            native(&mut routes, owner),
            NativeDecision::Select(MockDecision::Real)
        ));
        let (_, _, next) = routes.decide_call(owner, "GET", url, SentRequest::default, || true, 0);
        assert_eq!(next, MockDecision::Real);
    }

    fn next(
        registry: &mut Registry,
        url: &str,
        allowed: bool,
    ) -> (Option<RouteAction>, MockDecision) {
        let (decision, _, next) =
            registry.decide_call("app", "GET", url, SentRequest::default, || allowed, 0);
        (decision.map(|decision| decision.action), next)
    }

    #[test]
    fn routes_and_rules_answer_before_the_mock_selection() {
        let mut registry = Registry::default();
        mocked(&mut registry, "all");
        let mock = MockDecision::Mock {
            key: "GET **/devices/*".into(),
        };
        // No route: the selection answers.
        assert_eq!(
            next(&mut registry, "https://h/devices/1", true),
            (None, mock.clone())
        );
        // A fulfilling route answers first; the selection is not consulted.
        let matcher = UrlMatcher::glob("**/devices/1").unwrap();
        let id = registry
            .install(
                "run",
                "app",
                spec(matcher.clone(), None, fulfill(503)),
                || true,
            )
            .unwrap();
        assert_eq!(
            next(&mut registry, "https://h/devices/1", true),
            (Some(fulfill(503)), MockDecision::Real)
        );
        assert_eq!(registry.mocks.set("app").unwrap().keys[0].hits, 1);
        registry.remove("run", id);
        // `continue` and `patchJson` hand the call to the next layer.
        let id = registry
            .install(
                "run",
                "app",
                spec(matcher.clone(), None, RouteAction::Continue),
                || true,
            )
            .unwrap();
        assert_eq!(
            next(&mut registry, "https://h/devices/1", true),
            (Some(RouteAction::Continue), mock.clone())
        );
        registry.remove("run", id);
        let patch = RouteAction::Patch(serde_json::json!({ "a": 1 }));
        registry
            .install("run", "app", spec(matcher, None, patch.clone()), || true)
            .unwrap();
        assert_eq!(
            next(&mut registry, "https://h/devices/1", true),
            (Some(patch), mock)
        );
        // A mock never answers a host the app's policy refuses.
        registry.clear_run("run");
        assert_eq!(
            next(&mut registry, "https://h/devices/2", false),
            (None, MockDecision::Real)
        );
        // Under `none` the real backend answers.
        mocked(&mut registry, "none");
        assert_eq!(
            next(&mut registry, "https://h/devices/2", true),
            (None, MockDecision::Real)
        );
    }

    #[test]
    fn mocks_keep_the_wrapper_watching_and_log_who_answered() {
        let mut registry = Registry::default();
        assert_eq!(registry.watched(), 0);
        mocked(&mut registry, "all");
        assert_eq!(registry.watched(), 1);
        let (id, _) = registry
            .observe("app", "fetch", "GET", "https://h/devices/1")
            .expect("calls are logged while mocks are loaded");
        registry.decide_call(
            "app",
            "GET",
            "https://h/devices/1",
            SentRequest::default,
            || true,
            id,
        );
        let (other, _) = registry
            .observe("app", "fetch", "GET", "https://h/other")
            .unwrap();
        registry.decide_call(
            "app",
            "GET",
            "https://h/other",
            SentRequest::default,
            || true,
            other,
        );
        let calls = registry.calls.recent(0, 10, &[]);
        assert_eq!(calls[0]["answeredBy"], "mock (GET **/devices/*) · config");
        assert_eq!(calls[0]["source"], "mock");
        assert_eq!(calls[1]["answeredBy"], "unhandled · config");

        // A mock answer's hold is released by a reload or reset.
        let token = registry.hold_for_mock("app");
        assert!(registry.holds(token));
        registry.release_mock_holds(Some("other"));
        assert!(registry.holds(token));
        registry.release_mock_holds(Some("app"));
        assert!(!registry.holds(token));

        // A run's selection ends with the run.
        registry.begin_run("r");
        registry
            .mocks
            .select(
                lingxia_control_protocol::mock::MockOwner::Run("r".into()),
                lingxia_control_protocol::mock::MockMode::None,
                Vec::new(),
            )
            .unwrap();
        assert_eq!(
            next(&mut registry, "https://h/devices/1", true).1,
            MockDecision::Real
        );
        registry.clear_run("r");
        assert!(matches!(
            next(&mut registry, "https://h/devices/1", true).1,
            MockDecision::Mock { .. }
        ));
    }

    #[test]
    fn mock_selection_watches_even_without_loaded_app_handlers() {
        let mut registry = Registry::default();
        registry.mocks.selection.set(
            lingxia_control_protocol::mock::MockOwner::Baseline,
            lingxia_control_protocol::mock::MockMode::All,
            Vec::new(),
        );
        assert_ne!(registry.watched(), 0);
        let (id, _) = registry
            .observe("unlisted.app", "fetch", "POST", "https://h/orders")
            .expect("a session selection must keep observation active without a mock set");
        let (_, _, decision) = registry.decide_call(
            "unlisted.app",
            "POST",
            "https://h/orders",
            SentRequest::default,
            || true,
            id,
        );
        assert!(matches!(decision, MockDecision::Unhandled { .. }));
    }

    #[test]
    fn each_call_the_selection_answered_names_its_layer() {
        use lingxia_control_protocol::mock::{MockEntry, MockMode, MockOwner};
        let mut registry = Registry::default();
        mocked(&mut registry, "all");
        let answered = |registry: &mut Registry, url: &str| {
            let (id, _) = registry.observe("app", "fetch", "GET", url).unwrap();
            registry.decide_call("app", "GET", url, SentRequest::default, || true, id);
            registry.calls.find(id).unwrap().answered_by()
        };
        assert_eq!(
            answered(&mut registry, "https://h/devices/1"),
            "mock (GET **/devices/*) · config"
        );
        // `--mock none` replaces the config entirely.
        registry
            .mocks
            .selection
            .replace(MockOwner::Baseline, vec![MockEntry::Whole(MockMode::None)]);
        assert_eq!(
            answered(&mut registry, "https://h/devices/1"),
            "real · --mock"
        );
        // A live target changes only what it matches.
        registry
            .mocks
            .select(
                MockOwner::Dev,
                MockMode::All,
                vec!["GET **/devices/2".into()],
            )
            .unwrap();
        assert_eq!(
            answered(&mut registry, "https://h/devices/2"),
            "mock (GET **/devices/*) · live target"
        );
        assert_eq!(
            answered(&mut registry, "https://h/devices/1"),
            "real · --mock"
        );
        registry
            .mocks
            .select(MockOwner::Dev, MockMode::All, Vec::new())
            .unwrap();
        assert_eq!(
            answered(&mut registry, "https://h/devices/1"),
            "mock (GET **/devices/*) · live"
        );
        // A route answers before the selection, which is then not named.
        registry
            .install(
                "run",
                "app",
                spec(
                    UrlMatcher::glob("**/devices/1").unwrap(),
                    None,
                    fulfill(200),
                ),
                || true,
            )
            .unwrap();
        assert_eq!(
            answered(&mut registry, "https://h/devices/1"),
            "route **/devices/1"
        );
    }

    #[test]
    fn merge_patch_follows_rfc_7396() {
        use serde_json::json;
        // The RFC's own example (section 3).
        let mut target = json!({
            "title": "Goodbye!",
            "author": { "givenName": "John", "familyName": "Doe" },
            "tags": ["example", "sample"],
            "content": "This will be unchanged"
        });
        merge_patch(
            &mut target,
            &json!({
                "title": "Hello!",
                "phoneNumber": "+01-123-456-7890",
                "author": { "familyName": null },
                "tags": ["example"]
            }),
        );
        assert_eq!(
            target,
            json!({
                "title": "Hello!",
                "author": { "givenName": "John" },
                "tags": ["example"],
                "content": "This will be unchanged",
                "phoneNumber": "+01-123-456-7890"
            })
        );
        // Appendix A cases: a non-object patch replaces; an object patch
        // turns a non-object target into an object.
        let mut array = json!(["a", "b"]);
        merge_patch(&mut array, &json!(["c"]));
        assert_eq!(array, json!(["c"]));
        let mut scalar = json!("text");
        merge_patch(&mut scalar, &json!({ "a": { "bb": { "ccc": null } } }));
        assert_eq!(scalar, json!({ "a": { "bb": {} } }));
    }

    #[test]
    fn a_hang_is_held_until_its_route_is_removed_even_after_it_expired() {
        let mut registry = Registry::default();
        let matcher = UrlMatcher::glob("https://api.test/**").unwrap();
        let mut once = spec(matcher, None, RouteAction::Hang { token: 0 });
        once.times = Some(1);
        let id = registry.install("run", "app", once, || true).unwrap();
        let Some(RouteAction::Hang { token }) = registry.decide(
            "app",
            "GET",
            "https://api.test/slow",
            SentRequest::default,
            || true,
        ) else {
            panic!("expected a hang");
        };
        assert_ne!(token, 0);
        assert_eq!(registry.len(), 0, "times: 1 expired the route");
        assert!(registry.holds(token), "expiry alone does not release");
        assert_eq!(registry.requests("run", "app")[0].action, "hang");
        assert!(!registry.remove("run", id));
        assert!(!registry.holds(token), "removing the route releases it");

        // A run ending releases what its routes held.
        let matcher = UrlMatcher::glob("https://api.test/**").unwrap();
        registry
            .install(
                "run",
                "app",
                spec(matcher, None, RouteAction::Hang { token: 0 }),
                || true,
            )
            .unwrap();
        let Some(RouteAction::Hang { token }) = registry.decide(
            "app",
            "GET",
            "https://api.test/x",
            SentRequest::default,
            || true,
        ) else {
            panic!("expected a hang");
        };
        registry.clear_run("run");
        assert!(!registry.holds(token));
    }

    #[test]
    fn a_hang_never_stalls_a_refused_host() {
        let mut registry = Registry::default();
        let matcher = UrlMatcher::glob("**").unwrap();
        registry
            .install(
                "run",
                "app",
                spec(matcher, None, RouteAction::Hang { token: 0 }),
                || true,
            )
            .unwrap();
        assert_eq!(
            registry.decide(
                "app",
                "GET",
                "https://blocked.test/",
                SentRequest::default,
                || false
            ),
            Some(RouteAction::Continue)
        );
    }

    #[test]
    fn glob_semantics() {
        let glob = UrlMatcher::glob("**/v1/devices/*").unwrap();
        assert!(glob.is_match("https://api.example.com/v1/devices/abc"));
        assert!(!glob.is_match("https://api.example.com/v1/devices/abc/name"));
        assert!(glob.is_match("https://api.example.com/v1/devices/abc?x=1"));

        let deep = UrlMatcher::glob("https://api.example.com/**").unwrap();
        assert!(deep.is_match("https://api.example.com/a/b?c=d"));
        assert!(!deep.is_match("https://evil.example.com/a"));

        let literal = UrlMatcher::glob("**/search?q=a.b").unwrap();
        assert!(literal.is_match("http://x/search?q=a.b"));
        assert!(!literal.is_match("http://x/searchXq=aXb"));

        let alt = UrlMatcher::glob("**/*.{png,jpg}").unwrap();
        assert!(alt.is_match("http://x/a/b.png"));
        assert!(alt.is_match("http://x/b.jpg"));
        assert!(!alt.is_match("http://x/b.gif"));

        assert!(UrlMatcher::glob("").is_err());
        assert!(UrlMatcher::glob("**/{a,b").is_err());
        assert!(UrlMatcher::glob("**/{a?x=1,b}").is_err());
        assert!(UrlMatcher::glob("**/{a,b}?x=1").is_ok());
        // A URL is matched without its fragment, so this would never answer.
        assert!(UrlMatcher::glob("**/a#top").is_err());
    }

    #[test]
    fn two_globs_meet_where_their_paths_end_alike() {
        let many = format!("**/{{{}}}/{{a,b}}", ["x"; 20].join(","));
        for (one, other, expected) in [
            ("https://h/v1/*", "**/devices", true),
            ("https://h/**?env=dev", "**/devices", true),
            ("https://h/v1/*", "**/users/me", false),
            ("https://h/*.json", "**/devices", false),
            ("https://h/v1/*", "**", true),
            ("https://h/*/b", "https://h/a/*", true),
            ("https://h/*/b", "https://i/a/*", false),
            ("https://h/{a,c}/*", "https://h/{b,c}/*.json", true),
            ("https://h/{a,c}/*", "https://h/{b,d}/*.json", false),
            ("https://h/a", "**/a?x=1", true),
            // Its sample says it.
            ("https://h/a", "**/{a,b}", false),
            ("https://h/*?a=1", "**/x?a=2", false),
            ("**/devices/*", "**/users", true),
            ("**/orders/*/submit", "**/orders/42/*", true),
            ("**/checkout", "**/pay?mode=live", true),
            ("**/orders/*/submit", "**/orders/42/preview", false),
            (many.as_str(), "**/users", true),
        ] {
            let glob = |pattern| UrlMatcher::glob(pattern).unwrap();
            assert_eq!(glob(one).may_meet(&glob(other)), expected, "{one} {other}");
            assert_eq!(glob(other).may_meet(&glob(one)), expected, "{other} {one}");
        }
    }

    #[test]
    fn a_regex_meets_a_glob_it_may_find_something_in() {
        for (regex, glob, expected) in [
            (r"^https://h/v[12]/items$", "https://i/token?grant=1", false),
            (r"^https://h/v[12]/items$", "https://i/token", false),
            (r"^https://h/v[12]/items$", "https://h/v1/items", true),
            (r"^https://h/v[12]/items$", "**/v1/items", true),
            (r"/items$", "**/v1/items", true),
            (r"/items$", "**/users", true),
            (r"/items\?page=", "**/v1/items", true),
            (r"/items#top", "https://h/items?", true),
            // A bare `?` is the URL without one as well.
            (r"^https://h/items$", "https://h/items?", true),
            (r"^https://h/items$", "https://h/items?page=1", false),
            (r"/items", "https://h/*", true),
            (r"private", "**/orders", true),
            (r"private", "https://h/orders", true),
        ] {
            let (one, other) = (
                UrlMatcher::regex(regex, "").unwrap(),
                UrlMatcher::glob(glob).unwrap(),
            );
            assert_eq!(one.may_meet(&other), expected, "{regex} {glob}");
            assert_eq!(other.may_meet(&one), expected, "{glob} {regex}");
        }
    }

    #[test]
    fn a_globs_sample_is_a_url_it_matches() {
        for (glob, samples) in [
            ("**", &["https://any.test/~~?~~"][..]),
            ("**/devices/*", &["https://any.test/devices/~~?~~"]),
            ("**/a/**/b?page=*", &["https://any.test/a/~~/~~/b?page=~~"]),
            (
                "https://h/{a,b}/*.{png,jpg}",
                &[
                    "https://h/a/~~.png?~~",
                    "https://h/a/~~.jpg?~~",
                    "https://h/b/~~.png?~~",
                    "https://h/b/~~.jpg?~~",
                ],
            ),
        ] {
            let glob = UrlMatcher::glob(glob).unwrap();
            assert_eq!(glob.samples(), samples);
            for sample in samples {
                assert!(glob.is_match(sample), "{sample}");
            }
        }
        let regex = UrlMatcher::regex("a", "").unwrap();
        assert!(regex.samples().is_empty());
        assert!(UrlMatcher::glob("**").unwrap().covers(&regex));
        assert!(!UrlMatcher::glob("**/a").unwrap().covers(&regex));
    }

    #[test]
    fn a_glob_covers_the_query_only_when_it_writes_one() {
        let matches = |glob: &str, url: &str| UrlMatcher::glob(glob).unwrap().is_match(url);
        for url in [
            "https://h/v1/devices",
            "https://h/v1/devices?page=1",
            "https://h/v1/devices?next=/v1/users",
            "https://h/v1/devices#top",
            "https://h/v1/devices?page=1#top",
        ] {
            assert!(matches("**/devices", url), "{url}");
            assert!(!matches("**/users", url), "{url}");
        }
        assert!(!matches("**/devices", "https://h/v1/devices/7?page=1"));

        assert!(matches("**/devices?page=1", "https://h/devices?page=1"));
        assert!(matches("**/devices?page=1", "https://h/devices?page=1#top"));
        assert!(!matches("**/devices?page=1", "https://h/devices?page=2"));
        assert!(!matches("**/devices?page=1", "https://h/devices"));
        assert!(matches("**/devices?*", "https://h/devices?page=1"));
        assert!(matches("**/devices?*", "https://h/devices"));
        // A bare `?`: no query at all.
        assert!(matches("**/devices?", "https://h/devices"));
        assert!(!matches("**/devices?", "https://h/devices?page=1"));
    }

    #[test]
    fn a_glob_covers_another_only_when_that_is_certain() {
        let covers = |first: &str, later: &str| {
            let matcher = |url| super::super::scenario::parse_url_string(url).unwrap();
            matcher(first).covers(&matcher(later))
        };
        for (first, later) in [
            ("**/a", "**/a"),
            ("**", "https://h/a?b=1"),
            ("**/devices/*", "**/devices/7"),
            ("**/devices/*", "https://h/devices/7"),
            ("**/devices", "https://h/devices?page=1"),
            ("**/devices?*", "**/devices?page=1"),
            ("https://h/**", "https://h/a/b"),
            ("**", "/devices/"),
            ("/devices/i", "/devices/i"),
            ("**/a/**", "**/a/b/*"),
            ("**/a/**", "**/a/**/b"),
            ("https://h/*/{a,b}", "https://h/x/{b,a}"),
            // Plain text the pattern writes too.
            ("/devices\\//", "**/devices/*"),
            ("/orders/", "**/{orders,orders-old}"),
        ] {
            assert!(covers(first, later), "{first} over {later}");
        }
        for (first, later) in [
            ("**/devices/7", "**/devices/*"),
            ("**/devices/*", "**/devices/7/name"),
            // `/redirect?next=/devices?page=1` is the later one's alone.
            ("**/devices", "**/devices?page=1"),
            ("https://h/*.json", "https://h/*.json?v=1"),
            ("**/devices?page=1", "**/devices"),
            ("**/devices?*", "**/devices"),
            ("https://h/devices/*", "**/devices/7"),
            ("**/a/*", "**/a/**"),
            ("**/a/*/b", "**/a/**/b"),
            ("**/a", "**/{a,b}"),
            // `https://h/file` is the later one's alone.
            ("https://h/{,*/**}", "https://h/**"),
            // Two `*` that meet are not a `**`: `https://h/a/b`.
            ("https://h/*{*,x}", "https://h/**"),
            ("https://h/{a,*}*", "https://h/**"),
            ("https://h/{a,*}{*,b}", "https://h/**"),
            ("/orders/", "**/{orders,carts}"),
            ("/ab/", "**/a**b"),
            ("/a.b/", "**/a.b"),
            // True, but not proven.
            ("/devices/i", "/devices/"),
        ] {
            assert!(!covers(first, later), "{first} over {later}");
        }
    }

    #[test]
    fn regex_semantics_follow_regexp_test() {
        let re = UrlMatcher::regex(r"/v1/devices/\w+$", "").unwrap();
        assert!(re.is_match("https://h/v1/devices/abc"));
        assert!(!re.is_match("https://h/v1/devices/abc/x"));
        let ci = UrlMatcher::regex("DEVICES", "gi").unwrap();
        assert!(ci.is_match("https://h/v1/devices"));
        assert_eq!(ci.label(), "/DEVICES/gi");
        assert!(UrlMatcher::regex("(?=x)", "").is_err());
        assert!(UrlMatcher::regex("x", "z").is_err());
    }

    #[test]
    fn latest_matching_route_wins_and_method_filters() {
        let mut registry = Registry::default();
        let any = UrlMatcher::glob("**/devices/*").unwrap();
        registry
            .install("run", "app", spec(any.clone(), None, fulfill(200)), || true)
            .unwrap();
        registry
            .install("run", "app", spec(any, Some("PATCH"), fulfill(501)), || {
                true
            })
            .unwrap();

        assert_eq!(
            registry.decide(
                "app",
                "patch",
                "https://h/devices/1",
                SentRequest::default,
                || true
            ),
            Some(fulfill(501))
        );
        assert_eq!(
            registry.decide(
                "app",
                "GET",
                "https://h/devices/1",
                SentRequest::default,
                || true
            ),
            Some(fulfill(200))
        );
        assert_eq!(
            registry.decide(
                "other",
                "GET",
                "https://h/devices/1",
                SentRequest::default,
                || true
            ),
            None
        );
        assert_eq!(
            registry.decide(
                "app",
                "GET",
                "https://h/users/1",
                SentRequest::default,
                || true
            ),
            None
        );
    }

    #[test]
    fn times_expire_and_log_records_actions() {
        let mut registry = Registry::default();
        let matcher = UrlMatcher::glob("**/x").unwrap();
        let mut once = spec(matcher.clone(), None, RouteAction::Abort(AbortKind::Failed));
        once.times = Some(1);
        registry
            .install(
                "run",
                "app",
                spec(matcher, None, RouteAction::Continue),
                || true,
            )
            .unwrap();
        let aborting = registry.install("run", "app", once, || true).unwrap();

        assert_eq!(
            registry.decide("app", "GET", "http://h/x", SentRequest::default, || true),
            Some(RouteAction::Abort(AbortKind::Failed))
        );
        // The one-shot route is gone; the older continue route answers now.
        assert_eq!(
            registry.decide("app", "POST", "http://h/x", SentRequest::default, || true),
            Some(RouteAction::Continue)
        );
        assert!(!registry.remove("run", aborting));

        let log = registry.requests("run", "app");
        assert_eq!(log.len(), 2);
        assert_eq!((log[0].action, log[0].method.as_str()), ("abort", "GET"));
        assert_eq!(
            (log[1].action, log[1].method.as_str()),
            ("continue", "POST")
        );
        assert!(registry.requests("other-run", "app").is_empty());
    }

    #[test]
    fn disallowed_domains_are_not_fulfilled() {
        let mut registry = Registry::default();
        registry
            .install(
                "run",
                "app",
                spec(UrlMatcher::glob("**").unwrap(), None, fulfill(200)),
                || true,
            )
            .unwrap();
        assert_eq!(
            registry.decide(
                "app",
                "GET",
                "https://blocked/x",
                SentRequest::default,
                || false
            ),
            Some(RouteAction::Continue)
        );
        assert_eq!(registry.requests("run", "app")[0].status, None);
    }

    #[test]
    fn run_scoping_and_cleanup() {
        let mut registry = Registry::default();
        let matcher = UrlMatcher::glob("**").unwrap();
        assert!(
            registry
                .install(
                    "done",
                    "app",
                    spec(matcher.clone(), None, fulfill(200)),
                    || false
                )
                .is_err()
        );
        let a = registry
            .install(
                "a",
                "app",
                spec(matcher.clone(), None, fulfill(200)),
                || true,
            )
            .unwrap();
        registry
            .install(
                "b",
                "app",
                spec(matcher.clone(), None, fulfill(404)),
                || true,
            )
            .unwrap();
        registry
            .install("a", "other", spec(matcher, None, fulfill(500)), || true)
            .unwrap();
        // Another run cannot remove a route it does not own.
        assert!(!registry.remove("b", a));
        registry.decide("app", "GET", "http://h/", SentRequest::default, || true);

        registry.clear_run("b");
        assert_eq!(registry.len(), 2);
        assert!(registry.requests("b", "app").is_empty());
        assert_eq!(registry.remove_app("a", "app"), 1);
        registry.clear_run("a");
        assert_eq!(registry.len(), 0);
        assert_eq!(
            registry.decide("app", "GET", "http://h/", SentRequest::default, || true),
            None
        );
    }

    #[test]
    fn log_is_bounded() {
        let mut registry = Registry::default();
        registry
            .install(
                "run",
                "app",
                spec(UrlMatcher::glob("**").unwrap(), None, RouteAction::Continue),
                || true,
            )
            .unwrap();
        for i in 0..(MAX_LOG_ENTRIES + 5) {
            registry.decide(
                "app",
                "GET",
                &format!("http://h/{i}"),
                SentRequest::default,
                || true,
            );
        }
        let log = registry.requests("run", "app");
        assert_eq!(log.len(), MAX_LOG_ENTRIES);
        assert_eq!(log[0].url, "http://h/5");
    }
    #[test]
    fn request_body_is_cut_on_a_char_boundary() {
        let short = SentRequest::new(Vec::new(), Some("{}".into()), false);
        assert_eq!(
            (short.body.as_deref(), short.body_truncated),
            (Some("{}"), false)
        );

        // A 3-byte character straddles the limit and is dropped whole.
        let text = format!("{}\u{20ac}tail", "a".repeat(MAX_REQUEST_BODY_BYTES - 1));
        let long = SentRequest::new(Vec::new(), Some(text), false);
        assert!(long.body_truncated);
        assert_eq!(
            long.body.as_ref().unwrap().len(),
            MAX_REQUEST_BODY_BYTES - 1
        );

        let overflow = SentRequest::new(Vec::new(), Some("abc".into()), true);
        assert!(overflow.body_truncated);
        assert!(!SentRequest::new(Vec::new(), None, false).body_truncated);
    }

    #[test]
    fn logged_request_bodies_share_a_byte_budget() {
        let mut registry = Registry::default();
        registry
            .install(
                "run",
                "app",
                spec(UrlMatcher::glob("**").unwrap(), None, RouteAction::Continue),
                || true,
            )
            .unwrap();
        let body = "x".repeat(MAX_REQUEST_BODY_BYTES);
        let hits = MAX_LOG_BODY_BYTES / MAX_REQUEST_BODY_BYTES + 3;
        for i in 0..hits {
            registry.decide(
                "app",
                "POST",
                &format!("http://h/{i}"),
                || {
                    SentRequest::new(
                        vec![("x-n".into(), i.to_string())],
                        Some(body.clone()),
                        false,
                    )
                },
                || true,
            );
        }
        let log = registry.requests("run", "app");
        assert_eq!(log.len(), MAX_LOG_BODY_BYTES / MAX_REQUEST_BODY_BYTES);
        assert_eq!(log[0].url, "http://h/3");
        assert_eq!(
            log[0].request.headers,
            vec![("x-n".to_string(), "3".to_string())]
        );
        assert!(registry.log_body_bytes <= MAX_LOG_BODY_BYTES);
        registry.clear_run("run");
        assert_eq!(registry.log_body_bytes, 0);
    }

    fn catch_all(registry: &mut Registry, run: &str, app: &str) -> u64 {
        registry
            .install(
                run,
                app,
                spec(UrlMatcher::glob("**").unwrap(), None, RouteAction::Continue),
                || true,
            )
            .unwrap()
    }

    fn hit(registry: &mut Registry, app: &str, url: &str) {
        registry.decide(app, "GET", url, SentRequest::default, || true);
    }

    #[test]
    fn a_count_trim_reports_how_far_the_route_lost_requests() {
        let mut registry = Registry::default();
        let route = catch_all(&mut registry, "run", "app");
        for i in 0..(MAX_LOG_ENTRIES + 5) {
            hit(&mut registry, "app", &format!("http://h/{i}"));
        }
        let window = registry.requests_after("run", "app", Some(route), 0);
        assert_eq!(window.dropped_through, 5);
        assert_eq!(window.entries.len(), MAX_LOG_ENTRIES);
        assert_eq!(
            (window.entries[0].seq, window.entries[0].url.as_str()),
            (6, "http://h/5")
        );
        // A reader that had taken through seq 5 lost nothing; one at 3 did.
        let fresh = registry.requests_after("run", "app", Some(route), 1_000);
        assert_eq!(
            fresh
                .entries
                .iter()
                .map(|entry| entry.seq)
                .collect::<Vec<_>>(),
            vec![1_001, 1_002, 1_003, 1_004, 1_005]
        );
        assert!(fresh.dropped_through <= 1_000);
    }

    #[test]
    fn a_byte_trim_reports_how_far_the_route_lost_requests() {
        let mut registry = Registry::default();
        let route = catch_all(&mut registry, "run", "app");
        let body = "x".repeat(MAX_REQUEST_BODY_BYTES);
        let kept = MAX_LOG_BODY_BYTES / MAX_REQUEST_BODY_BYTES;
        for i in 0..kept + 3 {
            registry.decide(
                "app",
                "POST",
                &format!("http://h/{i}"),
                || SentRequest::new(Vec::new(), Some(body.clone()), false),
                || true,
            );
        }
        let window = registry.requests_after("run", "app", Some(route), 0);
        assert_eq!(window.dropped_through, 3);
        assert_eq!(window.entries.len(), kept);
        assert_eq!(window.entries[0].seq, 4);
    }

    #[test]
    fn another_app_crowding_the_log_is_charged_to_the_routes_it_dropped() {
        let mut registry = Registry::default();
        let quiet = catch_all(&mut registry, "run", "a");
        hit(&mut registry, "a", "http://a/1");
        let noisy = catch_all(&mut registry, "run", "b");
        for i in 0..MAX_LOG_ENTRIES {
            hit(&mut registry, "b", &format!("http://b/{i}"));
        }
        // App a's only request is gone, and its route says so.
        let a = registry.requests_after("run", "a", Some(quiet), 0);
        assert!(a.entries.is_empty());
        assert_eq!(a.dropped_through, 1);
        assert_eq!(
            registry.requests_after("run", "a", None, 0).dropped_through,
            1
        );
        let b = registry.requests_after("run", "b", Some(noisy), 0);
        assert_eq!((b.dropped_through, b.entries.len()), (0, MAX_LOG_ENTRIES));
        // Then app b loses one of its own; a route installed since lost none.
        hit(&mut registry, "b", "http://b/next");
        let b = registry.requests_after("run", "b", Some(noisy), 0);
        assert_eq!((b.dropped_through, b.entries.len()), (2, MAX_LOG_ENTRIES));
        let late = catch_all(&mut registry, "run", "c");
        hit(&mut registry, "c", "http://c/1");
        assert_eq!(
            registry
                .requests_after("run", "c", Some(late), 0)
                .dropped_through,
            0
        );
        // Another run's drops are not this run's.
        assert_eq!(
            registry
                .requests_after("other", "a", None, 0)
                .dropped_through,
            0
        );
    }

    #[test]
    fn requests_in_one_millisecond_differ_by_seq() {
        let mut registry = Registry::default();
        let route = catch_all(&mut registry, "run", "app");
        for i in 0..50 {
            hit(&mut registry, "app", &format!("http://h/{i}"));
        }
        let all = registry
            .requests_after("run", "app", Some(route), 0)
            .entries;
        let seqs: Vec<u64> = all.iter().map(|entry| entry.seq).collect();
        assert_eq!(seqs, (1..=50).collect::<Vec<_>>());
        // Resuming after any seq hands out exactly the rest, whatever the
        // timestamps.
        let rest = registry
            .requests_after("run", "app", Some(route), 20)
            .entries;
        assert_eq!(
            rest.first().map(|entry| entry.url.as_str()),
            Some("http://h/20")
        );
        assert_eq!(rest.len(), 30);
    }

    #[test]
    fn seq_is_never_reused_after_a_run_clears() {
        let mut registry = Registry::default();
        catch_all(&mut registry, "one", "app");
        for i in 0..(MAX_LOG_ENTRIES + 1) {
            hit(&mut registry, "app", &format!("http://h/{i}"));
        }
        registry.clear_run("one");
        assert!(registry.log_dropped.is_empty());
        let route = catch_all(&mut registry, "two", "app");
        hit(&mut registry, "app", "http://h/next");
        let window = registry.requests_after("two", "app", Some(route), 0);
        assert_eq!(window.entries[0].seq, MAX_LOG_ENTRIES as u64 + 2);
        assert_eq!(window.dropped_through, 0);
    }

    #[test]
    fn scenario_calls_count_seq_past_their_trim() {
        let mut scenario = InstalledScenario {
            preview: serde_json::Value::Null,
            id: 1,
            owner: "run".into(),
            appid: "app".into(),
            name: None,
            variant: None,
            source: None,
            file_id: None,
            rules: Vec::new(),
            installed_ms: 0,
            calls: VecDeque::new(),
            calls_total: 0,
            companion: false,
            native: Vec::new(),
            attempt: None,
        };
        let call = ScenarioCall {
            seq: 0,
            time_ms: 7,
            kind: "http",
            method: "GET".into(),
            url: "http://h/x".into(),
            body: None,
            rule: Some(1),
            action: "fulfill",
            status: Some(200),
            answered_by: None,
            no_match: None,
        };
        for _ in 0..3 {
            scenario.push_call(call.clone());
        }
        assert_eq!(scenario.dropped_through(), 0);
        assert_eq!(
            scenario
                .calls
                .iter()
                .map(|call| call.seq)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        for _ in 0..MAX_SCENARIO_CALLS {
            scenario.push_call(call.clone());
        }
        assert_eq!(scenario.dropped_through(), 3);
        assert_eq!(scenario.calls.front().map(|call| call.seq), Some(4));
        assert_eq!(
            scenario.calls.back().map(|call| call.seq),
            Some(MAX_SCENARIO_CALLS as u64 + 3)
        );
    }
    #[test]
    fn replacing_a_scenario_on_another_app_removes_the_old_http_half() {
        let mut routes = Registry::default();
        let install = |routes: &mut Registry, app: &str| {
            let parsed = crate::scenario::parse_scenario(
                &serde_json::json!({ "rules": [{ "http": "GET **", "status": 200 }] }),
                None,
            )
            .unwrap();
            let slot = crate::dev::installed(&parsed, None);
            routes
                .install_scenario("run", app, slot, parsed.http, || true)
                .unwrap()
        };
        let first = install(&mut routes, "first");
        let second = install(&mut routes, "second");
        assert!(routes.scenario(first.id).is_none());
        assert!(routes.scenario(second.id).is_some());
        assert_eq!(routes.run_scenarios.len(), 1);
        assert!(routes.routes.iter().all(|route| route.appid == "second"));
    }

    #[test]
    fn incomplete_scenario_transitions_never_fall_through_to_real_network() {
        let mut routes = Registry::default();
        routes.scenario_pending.insert(DEV_SESSION_OWNER.into());
        let (_, _, next) = routes.decide_call(
            "app",
            "GET",
            "https://h.test/x",
            SentRequest::default,
            || true,
            0,
        );
        assert!(matches!(next, MockDecision::Unhandled { .. }));
        routes.clear_run(DEV_SESSION_OWNER);
        let (_, _, next) = routes.decide_call(
            "app",
            "GET",
            "https://h.test/x",
            SentRequest::default,
            || true,
            0,
        );
        assert!(matches!(next, MockDecision::Real));
    }
}
