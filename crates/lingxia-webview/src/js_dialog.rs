//! What every platform's `alert`, `confirm` and `prompt` share: when one may show, and whose
//! name it carries.

use std::time::{Duration, Instant};

/// Dialogs a document may open in a row before the next one goes unseen.
const QUICK_DIALOGS: u32 = 3;
/// Opened sooner than this after the last one closed, a dialog is one of a row.
const QUICK: Duration = Duration::from_secs(1);

/// Keeps a document from holding the person in dialog after dialog.
#[derive(Debug, Default)]
pub struct DialogGate {
    row: u32,
    closed_at: Option<Instant>,
    muted: bool,
    ended: bool,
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

    /// Another document took the view: the last one's row is not its own.
    pub(crate) fn new_document(&mut self) {
        self.row = 0;
        self.closed_at = None;
        self.muted = false;
    }

    /// No dialog shows again, whatever document comes.
    pub(crate) fn end(&mut self) {
        self.ended = true;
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

/// The host of an absolute URL, without port or user name; `None` when it has none.
pub(crate) fn url_host(url: &str) -> Option<String> {
    let (_, rest) = url.trim().split_once("://")?;
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority: http::uri::Authority = rest[..end].parse().ok()?;
    let host = authority.host();
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// `url` as a log may hold it when its address is not the log's business: scheme and host.
pub fn url_without_address(url: &str) -> String {
    let title = dialog_title(url);
    match url.trim().split_once("://") {
        Some((scheme, _)) if !title.ends_with(':') => {
            format!("{}://{title}", scheme.to_ascii_lowercase())
        }
        _ => title,
    }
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
    fn another_document_starts_its_own_row_unless_dialogs_ended() {
        let mut gate = DialogGate::default();
        let now = Instant::now();
        for _ in 0..4 {
            gate.admit(now);
            gate.closed(now);
        }
        assert!(!gate.admit(now));
        gate.new_document();
        assert!(gate.admit(now));

        gate.end();
        gate.new_document();
        assert!(!gate.admit(now));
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
    fn a_url_without_its_address_keeps_the_scheme_and_host() {
        assert_eq!(
            url_without_address("https://user:pw@id.example.com:8443/p?code=secret#frag"),
            "https://id.example.com"
        );
        assert_eq!(
            url_without_address("myapp://signed-in?code=secret"),
            "myapp://signed-in"
        );
        assert_eq!(url_without_address("tel:+123"), "tel:");
        assert_eq!(url_without_address("data:text/html,secret"), "data:");
        assert_eq!(url_without_address("myapp:secret"), "myapp:");
    }
}
