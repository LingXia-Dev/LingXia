//! What every platform's `alert`, `confirm` and `prompt`, and our own questions about a site, share:
//! when one may show, whose name it carries, and how long an answer holds.

use crate::activation::TRANSIENT_ACTIVATION;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Dialogs a document may open in a row before the next one goes unseen.
const QUICK_DIALOGS: u32 = 3;
/// Opened sooner than this after the last one closed, a dialog is one of a row.
const QUICK: Duration = Duration::from_secs(1);

/// Keeps a site from holding the person in dialog after dialog, also over documents it loads itself.
#[derive(Debug, Default)]
pub struct DialogGate {
    row: u32,
    closed_at: Option<Instant>,
    muted: bool,
    ended: bool,
    /// The host of the page.
    site: Option<String>,
    /// The person's last act that led to no other site yet.
    acted_at: Option<Instant>,
}

impl DialogGate {
    /// Whether a dialog opening now shows. Otherwise it is answered as Cancel, unseen.
    pub fn admit(&mut self, now: Instant) -> bool {
        if self.muted || self.ended {
            return false;
        }
        let quick = self
            .closed_at
            .is_some_and(|closed| now.saturating_duration_since(closed) < QUICK);
        self.row = if quick { self.row + 1 } else { 1 };
        self.muted = self.row > QUICK_DIALOGS;
        !self.muted
    }

    /// A dialog that showed went.
    pub fn closed(&mut self, now: Instant) {
        self.closed_at = Some(now);
    }

    pub fn person_acted(&mut self, now: Instant) {
        self.acted_at = Some(now);
    }

    /// The view goes to `url`. A site does not answer for the one before it, but only the person
    /// leaves one: two sites that send each other on would go on asking.
    pub fn goes_to(&mut self, url: &str, now: Instant) {
        let site = url_host(url);
        if site == self.site {
            return;
        }
        self.site = site;
        let acted = self.acted_at.take();
        if acted.is_some_and(|at| now.saturating_duration_since(at) < TRANSIENT_ACTIVATION) {
            self.person_loads();
        }
    }

    /// The person loaded something: the row before is over.
    pub(crate) fn person_loads(&mut self) {
        self.row = 0;
        self.closed_at = None;
        self.muted = false;
    }

    /// No dialog shows again, whatever document comes.
    pub(crate) fn end(&mut self) {
        self.ended = true;
    }
}

/// What the person answered to our questions about sites, such as whether one gets the camera.
/// Each answer is for one origin and one question of one view.
#[derive(Debug, Default)]
pub struct SiteAnswers(HashMap<(String, String), bool>);

impl SiteAnswers {
    pub fn get(&self, origin: &str, question: &str) -> Option<bool> {
        self.0
            .get(&(origin.to_string(), question.to_string()))
            .copied()
    }

    pub fn keep(&mut self, origin: &str, question: &str, yes: bool) {
        self.0
            .insert((origin.to_string(), question.to_string()), yes);
    }

    /// The person loaded something: a no may be asked again. A site that loads itself changes
    /// nothing, or it could ask in a loop.
    pub(crate) fn person_loads(&mut self) {
        self.0.retain(|_, yes| *yes);
    }
}

/// The name a dialog carries: the host of the frame that asked. A frame without one (`data:`,
/// `about:`) is named by its scheme, so its dialog never passes for the app's own.
pub fn dialog_title(frame_url: &str) -> String {
    if let Some(host) = url_host(frame_url) {
        return host;
    }
    let scheme: String = frame_url
        .trim()
        .split(':')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        .take(32)
        .collect();
    if scheme.is_empty() {
        "about:".to_string()
    } else {
        format!("{}:", scheme.to_ascii_lowercase())
    }
}

/// Who asks for a user name and a password, as the question shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginServer {
    /// Scheme, host and port; the host alone when it asks from elsewhere.
    pub name: String,
    /// It is not the server of the page.
    pub elsewhere: bool,
    /// The connection is known to be plain http.
    pub unprotected: bool,
}

/// `host` asks in a view at `page`, the address that loads in it if one does. The engines tell the
/// host alone, so the scheme and the port are known only where the page has it, too.
pub fn login_server(host: &str, page: &str) -> LoginServer {
    let host = host.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    let ends_at = |authority: &http::uri::Authority| {
        authority
            .host()
            .trim_matches(['[', ']'])
            .to_ascii_lowercase()
            == host
    };
    let asked = scheme_and_authority(page).filter(|(_, authority)| ends_at(authority));
    let shown = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.clone()
    };
    let Some((scheme, authority)) = asked else {
        return LoginServer {
            name: shown,
            elsewhere: true,
            unprotected: false,
        };
    };
    let port = authority
        .port_u16()
        .filter(|port| !matches!((scheme.as_str(), port), ("http", 80) | ("https", 443)))
        .map(|port| format!(":{port}"))
        .unwrap_or_default();
    LoginServer {
        name: format!("{scheme}://{shown}{port}"),
        elsewhere: false,
        unprotected: scheme == "http",
    }
}

/// As [`login_server`], for an engine whose requests are seen: `servers` are the origins the page
/// asked, and `loading` says that `page` is an address on its way.
#[cfg(any(target_os = "android", test))]
pub(crate) fn login_server_among(
    host: &str,
    page: &str,
    loading: bool,
    servers: &[String],
) -> LoginServer {
    let of_page = login_server(host, page);
    if loading && !of_page.elsewhere {
        return of_page;
    }
    let mut asked = Vec::new();
    for server in servers.iter().map(|server| login_server(host, server)) {
        if !server.elsewhere && !asked.contains(&server) {
            asked.push(server);
        }
    }
    match asked.as_slice() {
        [] => of_page,
        [only] => LoginServer {
            elsewhere: of_page.elsewhere,
            ..only.clone()
        },
        // Which of them asks is not known.
        several => LoginServer {
            name: login_server(host, "").name,
            elsewhere: of_page.elsewhere,
            unprotected: several.iter().any(|server| server.unprotected),
        },
    }
}

/// The host of an absolute URL, without port or user name; `None` when it has none.
pub fn url_host(url: &str) -> Option<String> {
    let (_, authority) = scheme_and_authority(url)?;
    let host = authority.host();
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn scheme_and_authority(url: &str) -> Option<(String, http::uri::Authority)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    Some((scheme.to_ascii_lowercase(), rest[..end].parse().ok()?))
}

/// Keep paths only for lxapp files. A blob URL embeds another address.
pub fn url_without_address(url: &str) -> String {
    let url = url.trim();
    let Some((scheme, rest)) = url.split_once(':') else {
        return "?".to_string();
    };
    if !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return "?".to_string();
    }
    let scheme = scheme.to_ascii_lowercase();
    if matches!(scheme.as_str(), "lx" | "lingxia") && rest.starts_with("//") {
        return url[..url.find(['?', '#']).unwrap_or(url.len())].to_string();
    }
    if !matches!(scheme.as_str(), "file" | "data" | "blob")
        && rest.starts_with("//")
        && let Some(host) = url_host(url)
    {
        return format!("{scheme}://{host}");
    }
    format!("{scheme}:")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn the_fourth_quick_dialog_and_every_later_one_go_unseen() {
        let mut gate = DialogGate::default();
        let mut now = Instant::now();
        for _ in 0..3 {
            assert!(gate.admit(now));
            now += 5_000 * MS;
            gate.closed(now);
            now += 10 * MS;
        }
        assert!(!gate.admit(now));
        assert!(!gate.admit(now + 60_000 * MS));
    }

    #[test]
    fn dialogs_a_person_has_time_between_all_show() {
        let mut gate = DialogGate::default();
        let mut now = Instant::now();
        for _ in 0..10 {
            assert!(gate.admit(now));
            gate.closed(now);
            now += 1_000 * MS;
        }
    }

    #[test]
    fn the_person_s_own_load_starts_a_new_row_unless_dialogs_ended() {
        let mut gate = DialogGate::default();
        let now = Instant::now();
        for _ in 0..4 {
            gate.admit(now);
            gate.closed(now);
        }
        assert!(!gate.admit(now));
        gate.person_loads();
        assert!(gate.admit(now));

        gate.end();
        gate.person_loads();
        assert!(!gate.admit(now));
    }

    #[test]
    fn a_muted_site_mutes_no_other_the_person_goes_to() {
        let start = Instant::now();
        let muted = || {
            let mut gate = DialogGate::default();
            gate.goes_to("https://a.test/", start);
            for _ in 0..4 {
                gate.admit(start);
                gate.closed(start);
            }
            gate
        };
        let later = start + 10_000 * MS;

        let mut gate = muted();
        gate.person_acted(later);
        gate.goes_to("https://a.test/next", later);
        assert!(!gate.admit(later), "the same site");
        gate.goes_to("https://b.test/", later);
        assert!(gate.admit(later), "a redirect of the same tap");

        let mut gate = muted();
        gate.goes_to("https://b.test/", later);
        gate.goes_to("https://a.test/", later);
        assert!(!gate.admit(later), "sites that send each other on");

        let mut gate = muted();
        gate.person_acted(start);
        gate.goes_to("https://b.test/", later);
        assert!(!gate.admit(later), "a tap long before");
    }

    #[test]
    fn an_answer_is_for_one_origin_and_question_and_the_person_s_load_forgets_a_no() {
        let mut answers = SiteAnswers::default();
        answers.keep("https://a.test", "camera", true);
        answers.keep("https://a.test", "location", false);
        assert_eq!(answers.get("https://a.test", "camera"), Some(true));
        assert_eq!(answers.get("https://a.test", "location"), Some(false));
        assert_eq!(answers.get("http://a.test", "camera"), None);
        assert_eq!(answers.get("https://a.test", "microphone"), None);

        answers.person_loads();
        assert_eq!(answers.get("https://a.test", "camera"), Some(true));
        assert_eq!(answers.get("https://a.test", "location"), None);
    }

    #[test]
    fn a_dialog_is_named_by_the_host_of_its_frame() {
        assert_eq!(
            dialog_title("https://user@Login.Example.com:8443/a?code=1#x"),
            "login.example.com"
        );
        assert_eq!(dialog_title("http://127.0.0.1:8080/"), "127.0.0.1");
        assert_eq!(dialog_title("data:text/html,<b>My App</b>"), "data:");
        assert_eq!(dialog_title("about:srcdoc"), "about:");
        assert_eq!(dialog_title(""), "about:");
    }

    #[test]
    fn a_login_names_its_server_and_says_when_it_is_elsewhere_or_unprotected() {
        let asked = |host: &str, page: &str| {
            let server = login_server(host, page);
            (server.name, server.elsewhere, server.unprotected)
        };
        let at = |name: &str, elsewhere, unprotected| (name.to_string(), elsewhere, unprotected);
        assert_eq!(
            asked("Router.test", "http://me:pw@router.test:8080/a?b=c d"),
            at("http://router.test:8080", false, true)
        );
        assert_eq!(
            asked("bank.test", "https://bank.test:443/"),
            at("https://bank.test", false, false)
        );
        assert_eq!(
            asked("evil.test", "https://bank.test/"),
            at("evil.test", true, false)
        );
        for host in ["::1", "[::1]"] {
            assert_eq!(
                asked(host, "http://[::1]:81/"),
                at("http://[::1]:81", false, true)
            );
        }
        assert_eq!(asked("::1", "about:blank"), at("[::1]", true, false));
    }

    #[test]
    fn a_login_is_named_by_the_server_the_page_asked() {
        let asked = |page: &str, loading, servers: &[&str]| {
            let servers: Vec<String> = servers.iter().map(|server| server.to_string()).collect();
            let server = login_server_among("img.test", page, loading, &servers);
            (server.name, server.elsewhere, server.unprotected)
        };
        let at = |name: &str, elsewhere, unprotected| (name.to_string(), elsewhere, unprotected);
        assert_eq!(
            asked(
                "https://a.test/",
                false,
                &["https://a.test", "http://img.test:8080"]
            ),
            at("http://img.test:8080", true, true)
        );
        assert_eq!(
            asked(
                "https://img.test/",
                false,
                &["https://img.test", "http://img.test:8080"]
            ),
            at("img.test", false, true),
            "either may ask"
        );
        assert_eq!(
            asked("https://img.test/", true, &["http://img.test"]),
            at("https://img.test", false, false),
            "the address on its way asks"
        );
        assert_eq!(
            asked("https://a.test/", false, &["https://a.test"]),
            at("img.test", true, false),
            "a redirect of a part of the page goes unseen"
        );
    }

    #[test]
    fn a_url_without_its_address_keeps_the_scheme_and_host() {
        assert_eq!(
            url_without_address("https://user:pw@id.example.com:8443/p?code=secret#frag"),
            "https://id.example.com"
        );
        assert_eq!(
            url_without_address("myapp://signed-in?code=secret"),
            "myapp://signed-in"
        );
        assert_eq!(url_without_address("lx://app/a?q#f"), "lx://app/a");
        assert_eq!(url_without_address("FILE://share/private"), "file:");
        assert_eq!(
            url_without_address("blob:https://id.example/secret"),
            "blob:"
        );
        assert_eq!(url_without_address("data://private/text"), "data:");
        assert_eq!(url_without_address("https:///private"), "https:");
        assert_eq!(url_without_address("not an address"), "?");
        assert_eq!(url_without_address("path?next=https://private"), "?");
        assert_eq!(url_without_address("tel:+123"), "tel:");
        assert_eq!(url_without_address("data:text/html,secret"), "data:");
        assert_eq!(url_without_address("myapp:secret"), "myapp:");
    }
}
