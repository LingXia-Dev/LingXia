//! What programs say they are doing: the Program Status Protocol, OSC 7501, revision 0.4.
//!
//! Everything in a report is untrusted. The limits are the specification's.

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde::Serialize;

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

const MAX_REPORT: usize = 4096;
const MAX_KEY: usize = 16;
const MAX_NAME: usize = 32;
const MAX_ID: usize = 128;
const MAX_DEPTH: usize = 8;
const MAX_TITLE: (usize, usize) = (256, 192);
const MAX_MESSAGE: (usize, usize) = (2732, 2048);
const MAX_RECORDS: usize = 256;

pub const SUPPORT_REPLY: &str =
    "\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramState {
    Idle,
    Working,
    /// Finished, and the user has not seen the result.
    Done,
    /// Cannot go on until the user does something.
    Blocked,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockedKind {
    Permission,
    Question,
    Auth,
}

/// What one program, or one part of its work, last reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramStatus {
    /// A path such as `build/test`; empty for the program itself.
    pub id: String,
    pub state: ProgramState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_on: Option<BlockedKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// Such as `cargo` or `claude-code`; an ancestor's if this one has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Report {
    Set(ProgramStatus),
    Clear(String),
}

fn is_name(text: &str) -> bool {
    (1..=MAX_NAME).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.+-".contains(&byte))
}

fn is_id(text: &str) -> bool {
    text.len() <= MAX_ID && text.split('/').count() <= MAX_DEPTH && text.split('/').all(is_name)
}

/// `None` if the text breaks a rule, which discards the report.
fn decode_text(value: &str, (encoded, decoded): (usize, usize)) -> Option<String> {
    if value.len() > encoded {
        return None;
    }
    let bytes = BASE64.decode(value).ok()?;
    let mut text = String::from_utf8(bytes).ok()?;
    // Hosts show it outside the grid, where it could turn around or hide the text beside it.
    text.retain(|ch| !matches!(ch, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'));
    (text.len() <= decoded && !text.chars().any(char::is_control)).then_some(text)
}

fn parse(body: &str) -> Option<Report> {
    // With `OSC 7501 ;` and the terminator.
    if body.len() + 9 > MAX_REPORT {
        return None;
    }
    let (mut state, mut kind, mut progress) = (None, None, None);
    let (mut id, mut app, mut title, mut message) = (None, None, None, None);
    for pair in body.split(':') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key.len() > MAX_KEY {
            return None;
        }
        let valid = value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.,+/=-".contains(&byte));
        if !valid || key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_lowercase()) {
            continue;
        }
        match key {
            "state" => state = Some(value),
            "kind" => kind = Some(value),
            "progress" => progress = Some(value),
            "id" => id = Some(value),
            "app" => app = Some(value),
            "title" => title = Some(value),
            "msg" => message = Some(value),
            _ => {}
        }
    }
    let title = match title {
        Some(title) => Some(decode_text(title, MAX_TITLE)?),
        None => None,
    };
    let message = match message {
        Some(message) => Some(decode_text(message, MAX_MESSAGE)?),
        None => None,
    };
    let id = match id {
        Some(id) if !is_id(id) => return None,
        id => id.unwrap_or_default().to_owned(),
    };
    let state = match state? {
        "idle" => ProgramState::Idle,
        "working" => ProgramState::Working,
        "done" => ProgramState::Done,
        "blocked" => ProgramState::Blocked,
        "error" => ProgramState::Error,
        "clear" => return Some(Report::Clear(id)),
        _ => return None,
    };
    let blocked_on = match kind {
        _ if state != ProgramState::Blocked => None,
        Some("permission") => Some(BlockedKind::Permission),
        Some("question") => Some(BlockedKind::Question),
        Some("auth") => Some(BlockedKind::Auth),
        _ => None,
    };
    let progress = progress
        .filter(|_| matches!(state, ProgramState::Working | ProgramState::Blocked))
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse::<u8>().ok())
        .filter(|value| *value <= 100);
    Some(Report::Set(ProgramStatus {
        id,
        state,
        blocked_on,
        progress,
        app: app.filter(|app| is_name(app)).map(str::to_owned),
        title,
        message,
    }))
}

/// Whether `id` is `above` or beneath it. Everything is beneath the root.
fn is_within(id: &str, above: &str) -> bool {
    above.is_empty()
        || id
            .strip_prefix(above)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The records of one terminal, the one updated last at the end.
#[derive(Debug, Default)]
pub struct ProgramStatuses {
    records: Vec<ProgramStatus>,
    generation: u64,
}

impl ProgramStatuses {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Applies the body of a report, which follows `7501;`.
    pub fn report(&mut self, body: &str) {
        match parse(body) {
            Some(Report::Set(record)) => {
                if self.records.last() == Some(&record) {
                    return;
                }
                self.records.retain(|other| other.id != record.id);
                if self.records.len() == MAX_RECORDS {
                    self.records.remove(0);
                }
                self.records.push(record);
                self.generation += 1;
            }
            Some(Report::Clear(id)) => self.keep(|record| !is_within(&record.id, &id)),
            None => {}
        }
    }

    /// The program ended or a shell prompt began: nothing is under way any more.
    pub fn end_running(&mut self) {
        self.keep(|record| matches!(record.state, ProgramState::Done | ProgramState::Error));
    }

    /// The user has seen what is finished.
    pub fn acknowledge(&mut self) {
        self.keep(|record| !matches!(record.state, ProgramState::Done | ProgramState::Error));
    }

    pub fn clear(&mut self) {
        self.keep(|_| false);
    }

    fn keep(&mut self, wanted: impl FnMut(&ProgramStatus) -> bool) {
        let before = self.records.len();
        self.records.retain(wanted);
        if self.records.len() != before {
            self.generation += 1;
        }
    }

    pub fn records(&self) -> Vec<ProgramStatus> {
        self.records
            .iter()
            .cloned()
            .map(|mut record| {
                record.app = record.app.or_else(|| self.inherited_app(&record.id));
                record
            })
            .collect()
    }

    fn inherited_app(&self, id: &str) -> Option<String> {
        let mut above = id;
        while !above.is_empty() {
            above = above.rsplit_once('/').map_or("", |(parent, _)| parent);
            let parent = self.records.iter().find(|record| record.id == above);
            if let Some(app) = parent.and_then(|record| record.app.clone()) {
                return Some(app);
            }
        }
        None
    }

    /// The one record to show where there is room for one: whoever waits for the user first.
    pub fn most_urgent(&self) -> Option<ProgramStatus> {
        let urgency = |state| match state {
            ProgramState::Blocked => 4,
            ProgramState::Error => 3,
            ProgramState::Done => 2,
            ProgramState::Working => 1,
            ProgramState::Idle => 0,
        };
        self.records()
            .into_iter()
            .max_by_key(|record| urgency(record.state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(reports: &[&str]) -> ProgramStatuses {
        let mut statuses = ProgramStatuses::default();
        for report in reports {
            statuses.report(report);
        }
        statuses
    }

    fn only(report: &str) -> Option<ProgramStatus> {
        after(&[report]).records().pop()
    }

    #[test]
    fn a_report_says_why_a_program_waits() {
        let record = only(
            "state=blocked:kind=permission:app=terraform:msg=QXBwbHkgMyB0byBhZGQsIDEgdG8gY2hhbmdlLCAwIHRvIGRlc3Ryb3k/",
        )
        .unwrap();
        assert_eq!(record.state, ProgramState::Blocked);
        assert_eq!(record.blocked_on, Some(BlockedKind::Permission));
        assert_eq!(record.app.as_deref(), Some("terraform"));
        assert_eq!(
            record.message.as_deref(),
            Some("Apply 3 to add, 1 to change, 0 to destroy?")
        );
    }

    #[test]
    fn what_breaks_a_rule_is_ignored_or_discards_the_report() {
        // Skipped, and the rest applies.
        let record = only("nonsense: state = working :progress=101:kind=auth:later=x:=y").unwrap();
        assert_eq!(record.state, ProgramState::Working);
        assert_eq!((record.progress, record.blocked_on), (None, None));
        assert_eq!(
            only("state=working:progress=40").unwrap().progress,
            Some(40)
        );
        assert_eq!(only("state=done:progress=40").unwrap().progress, None);
        assert_eq!(only("state=idle:app=a/b").unwrap().app, None);
        // Padding may be left out.
        assert_eq!(
            only("state=done:msg=SGVhbHRoeQ")
                .unwrap()
                .message
                .as_deref(),
            Some("Healthy")
        );

        for discarded in [
            "",
            "app=brew",
            "state=paused",
            "state=done:msg=*",
            "state=done:msg=YQ=b",
            // A newline.
            "state=done:msg=YQpi",
            "state=done:id=a//b",
            "state=done:id=1/2/3/4/5/6/7/8/9",
            "state=done:averylongkeyindeed=1",
        ] {
            let kept = only(discarded);
            let skipped_pair = discarded == "state=done:msg=*";
            assert_eq!(kept.is_some(), skipped_pair, "{discarded}");
        }
        let long = format!("state=done:msg={}", "QUFB".repeat(700));
        assert_eq!(only(&long), None);
    }

    #[test]
    fn clearing_takes_what_is_beneath() {
        let reports = [
            "state=working:app=make",
            "state=working:id=build",
            "state=working:id=build/test",
            "state=working:id=builder",
        ];
        let mut statuses = after(&reports);
        assert_eq!(statuses.records()[2].app.as_deref(), Some("make"));
        statuses.report("state=clear:id=build");
        let ids: Vec<_> = statuses.records().into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["", "builder"]);
        statuses.report("state=clear");
        assert!(statuses.records().is_empty());
    }

    #[test]
    fn a_prompt_ends_what_was_running_and_keeps_the_results() {
        let mut statuses = after(&[
            "state=working",
            "state=done:id=a",
            "state=blocked:id=b",
            "state=error:id=c",
        ]);
        assert_eq!(statuses.most_urgent().unwrap().id, "b");
        statuses.end_running();
        assert_eq!(statuses.records().len(), 2);
        assert_eq!(statuses.most_urgent().unwrap().id, "c");
        statuses.acknowledge();
        assert!(statuses.records().is_empty());
    }

    #[test]
    fn records_are_bounded() {
        let mut statuses = ProgramStatuses::default();
        for index in 0..1000 {
            statuses.report(&format!("state=working:id={index}"));
        }
        assert_eq!(statuses.records().len(), MAX_RECORDS);
        assert_eq!(statuses.records()[0].id, "744");
    }
}
