//! Whose prompt is on the iPhone's screen, and whether a button of it may be pressed.
//!
//! iOS does not say which app a permission prompt is for. It quotes the app's
//! name in the title and shows the app's own usage text, so a prompt is the
//! app's only when it carries both while the app is in front.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Permissions whose prompt was checked on a phone to show the usage text unchanged.
const VERIFIED: &[&str] = &["camera", "microphone"];
const QUOTES: &[(char, char)] = &[
    ('“', '”'),
    ('”', '”'),
    ('„', '“'),
    ('„', '”'),
    ('«', '»'),
    ('»', '«'),
    ('‹', '›'),
    ('‘', '’'),
    ('’', '’'),
    ('‚', '‘'),
    ('「', '」'),
    ('『', '』'),
    ('《', '》'),
    ('"', '"'),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Entry {
    pub text: String,
    /// `[x, y, width, height]` in screen pixels.
    pub frame: [i32; 4],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Alert {
    pub title: String,
    pub frame: [i32; 4],
    /// The title, then the message.
    pub texts: Vec<Entry>,
    pub buttons: Vec<Entry>,
}

/// The screen as the runner read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Reading {
    /// The app under test is in front.
    pub foreground: bool,
    pub alerts: usize,
    #[serde(default)]
    pub alert: Option<Alert>,
}

/// What the app calls itself and says of each permission, in every language it ships.
#[derive(Debug, Default)]
pub(super) struct AppTexts {
    names: BTreeSet<String>,
    /// Usage text → the permissions it is for.
    usage: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Seen<'a> {
    Nothing,
    /// Not shown to be the app's.
    Foreign(String),
    /// The prompt names the app. `clickable` holds the permissions it asks for, or why no
    /// button of it may be pressed.
    Prompt {
        alert: &'a Alert,
        clickable: Result<Vec<String>, String>,
    },
}

/// One spelling: whitespace runs are one space, direction marks are gone.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `NSCameraUsageDescription` → `camera`.
fn permission(key: &str) -> Option<String> {
    let name = key.strip_suffix("UsageDescription")?;
    let name = name.strip_prefix("NS").unwrap_or(name);
    let mut chars = name.chars();
    let first = chars.next()?;
    Some(first.to_lowercase().chain(chars).collect())
}

impl AppTexts {
    pub(super) fn of_bundle(app: &Path) -> Result<Self> {
        let mut texts = Self::default();
        texts.add(&property_list(&app.join("Info.plist"))?);
        for entry in std::fs::read_dir(app).with_context(|| format!("reading {}", app.display()))? {
            let strings = entry?.path().join("InfoPlist.strings");
            if strings.is_file() {
                texts.add(&property_list(&strings)?);
            }
        }
        if texts.names.is_empty() {
            bail!("{} names no app", app.display());
        }
        Ok(texts)
    }

    fn add(&mut self, entries: &plist::Dictionary) {
        for (key, value) in entries {
            let Some(text) = value.as_string().map(plain).filter(|text| !text.is_empty()) else {
                continue;
            };
            if matches!(key.as_str(), "CFBundleDisplayName" | "CFBundleName") {
                self.names.insert(text);
            } else if let Some(permission) = permission(key) {
                self.usage.entry(text).or_default().insert(permission);
            }
        }
    }

    fn names_app(&self, title: &str) -> bool {
        let title = plain(title);
        self.names.iter().any(|name| {
            let quotable = !name
                .chars()
                .any(|c| QUOTES.iter().any(|(open, close)| c == *open || c == *close));
            quotable
                && QUOTES.iter().any(|(open, close)| {
                    title.contains(&format!("{open}{name}{close}"))
                        // French sets a space inside its quotes.
                        || title.contains(&format!("{open} {name} {close}"))
                })
        })
    }

    pub(super) fn judge<'a>(&self, reading: &'a Reading) -> Seen<'a> {
        let foreign = |why: &str| Seen::Foreign(why.to_string());
        let alert = match (reading.alerts, &reading.alert) {
            (0, _) => return Seen::Nothing,
            (1, Some(alert)) => alert,
            (1, None) => return foreign("the prompt changed while it was read"),
            _ => return foreign("more than one system prompt is up"),
        };
        if !reading.foreground {
            return foreign("a system prompt is up, and the app under test is not in front");
        }
        if !self.names_app(&alert.title) {
            return foreign("the system prompt on screen does not name the app under test");
        }
        Seen::Prompt {
            alert,
            clickable: self.permissions(alert),
        }
    }

    fn permissions(&self, alert: &Alert) -> Result<Vec<String>, String> {
        let title = plain(&alert.title);
        let mut messages = alert
            .texts
            .iter()
            .map(|entry| plain(&entry.text))
            .filter(|text| *text != title);
        let message = messages.next().unwrap_or_default();
        let asked = match self.usage.get(&message) {
            Some(asked) if messages.next().is_none() => asked,
            _ => {
                return Err(
                    "this prompt does not show a usage text of the app's own (a notification \
                     prompt never does), so it is not proven to be the app's; answer it on the \
                     iPhone"
                        .to_string(),
                );
            }
        };
        match asked.iter().find(|kind| !VERIFIED.contains(&kind.as_str())) {
            Some(kind) => Err(format!(
                "the {kind} prompt is not verified for clicks (verified: {}); answer it on the \
                 iPhone",
                VERIFIED.join(", ")
            )),
            None => Ok(asked.iter().cloned().collect()),
        }
    }
}

/// Any property list, the old text form of `.strings` files included.
fn property_list(path: &Path) -> Result<plist::Dictionary> {
    let output = crate::platform::android::dialog_operator::output_within(
        Command::new("plutil")
            .args(["-convert", "xml1", "-o", "-", "--"])
            .arg(path),
        Duration::from_secs(5),
    )
    .with_context(|| format!("reading {}", path.display()))?;
    if !output.status.success() {
        bail!("{} is not a property list", path.display());
    }
    plist::Value::from_reader(std::io::Cursor::new(output.stdout))?
        .into_dictionary()
        .with_context(|| format!("{} is not a dictionary", path.display()))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const CAMERA: &str = "Used to take photos.";

    pub(in super::super) fn entry(text: &str) -> Entry {
        Entry {
            text: text.into(),
            frame: [0, 0, 10, 10],
        }
    }

    pub(in super::super) fn reading(title: &str, message: &str) -> Reading {
        Reading {
            foreground: true,
            alerts: 1,
            alert: Some(Alert {
                title: title.into(),
                frame: [0, 0, 100, 100],
                texts: vec![entry(title), entry(message)],
                buttons: vec![entry("Don’t Allow"), entry("Allow")],
            }),
        }
    }

    pub(in super::super) fn texts(entries: &[(&str, &str)]) -> AppTexts {
        let mut texts = AppTexts::default();
        for (key, value) in entries {
            let mut one = plist::Dictionary::new();
            one.insert((*key).into(), (*value).into());
            texts.add(&one);
        }
        texts
    }

    fn app() -> AppTexts {
        texts(&[
            ("CFBundleDisplayName", "Demo"),
            ("NSCameraUsageDescription", CAMERA),
            ("NSMicrophoneUsageDescription", "Used to record."),
            ("NSContactsUsageDescription", "Used to find friends."),
            ("NSSiriUsageDescription", " "),
        ])
    }

    fn clickable(seen: Seen) -> Result<Vec<String>, String> {
        match seen {
            Seen::Prompt { clickable, .. } => clickable,
            other => panic!("not the app's prompt: {other:?}"),
        }
    }

    #[test]
    fn the_apps_own_permission_prompt_is_clickable() {
        for title in [
            "“Demo” Would Like to Access the Camera",
            "« Demo » souhaite accéder à l’appareil photo",
            "«\u{a0}Demo\u{a0}» souhaite accéder",
            "“\u{2068}Demo\u{2069}”想访问相机",
            "「Demo」がカメラへのアクセスを求めています",
        ] {
            let up = reading(title, "Used  to take\nphotos.");
            assert_eq!(
                clickable(app().judge(&up)),
                Ok(vec!["camera".into()]),
                "{title}"
            );
        }
    }

    #[test]
    fn a_prompt_that_is_not_the_apps_is_foreign() {
        let title = "“Demo” Would Like to Access the Camera";
        let mut behind = reading(title, CAMERA);
        behind.foreground = false;
        let mut two = reading(title, CAMERA);
        (two.alerts, two.alert) = (2, None);
        let mut torn = reading(title, CAMERA);
        torn.alert = None;
        for up in [
            behind,
            two,
            torn,
            reading("“Demo Pro” Would Like to Access the Camera", CAMERA),
            reading("Demo Would Like to Access the Camera", CAMERA),
            reading("Software Update", CAMERA),
        ] {
            assert!(matches!(app().judge(&up), Seen::Foreign(_)), "{up:?}");
        }
        let none = Reading {
            foreground: true,
            alerts: 0,
            alert: None,
        };
        assert_eq!(app().judge(&none), Seen::Nothing);
        // A quoted name could be a piece of another app's.
        let quoted = texts(&[("CFBundleName", "A” “B")]);
        let up = reading("“A” “B” Would Like", CAMERA);
        assert!(matches!(quoted.judge(&up), Seen::Foreign(_)));
    }

    #[test]
    fn a_prompt_without_the_apps_text_or_of_an_unverified_kind_is_only_shown() {
        let notification = reading(
            "“Demo” Would Like to Send You Notifications",
            "Notifications may include alerts, sounds and icon badges.",
        );
        let refused = clickable(app().judge(&notification)).unwrap_err();
        assert!(refused.contains("notification prompt"), "{refused}");

        let contacts = reading(
            "“Demo” Would Like to Access Contacts",
            "Used to find friends.",
        );
        let refused = clickable(app().judge(&contacts)).unwrap_err();
        assert!(refused.contains("contacts"), "{refused}");

        for message in ["", " ", "Used to take photos. Really."] {
            let up = reading("“Demo” Would Like", message);
            assert!(clickable(app().judge(&up)).is_err(), "{message:?}");
        }
        let mut longer = reading("“Demo” Would Like", CAMERA);
        longer.alert.as_mut().unwrap().texts.push(entry("More."));
        assert!(clickable(app().judge(&longer)).is_err());
    }

    #[test]
    fn a_text_shared_by_permissions_needs_them_all_verified() {
        let shared = |other: &str| {
            texts(&[
                ("CFBundleName", "Demo"),
                ("NSCameraUsageDescription", CAMERA),
                (other, CAMERA),
            ])
        };
        let up = reading("“Demo” Would Like", CAMERA);
        assert_eq!(
            clickable(shared("NSMicrophoneUsageDescription").judge(&up)),
            Ok(vec!["camera".into(), "microphone".into()])
        );
        assert!(clickable(shared("NSContactsUsageDescription").judge(&up)).is_err());
    }

    #[test]
    fn a_bundles_texts_come_from_every_language() {
        let app = tempfile::tempdir().unwrap();
        std::fs::write(
            app.path().join("Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
            <key>CFBundleName</key><string>Demo</string>
            <key>NSCameraUsageDescription</key><string>Used to take photos.</string>
            </dict></plist>"#,
        )
        .unwrap();
        std::fs::create_dir(app.path().join("zh-Hans.lproj")).unwrap();
        std::fs::write(
            app.path().join("zh-Hans.lproj/InfoPlist.strings"),
            "\"CFBundleDisplayName\" = \"示例\";\n\"NSCameraUsageDescription\" = \"用于拍照\";\n",
        )
        .unwrap();
        let texts = AppTexts::of_bundle(app.path()).unwrap();
        let up = reading("“示例”想访问相机", "用于拍照");
        assert_eq!(clickable(texts.judge(&up)), Ok(vec!["camera".into()]));
        assert!(AppTexts::of_bundle(&app.path().join("none")).is_err());
    }
}
