//! What the platform keyboard does for one editor. Core decides; adapters map
//! each field onto their IME, return key, autofill and picker APIs.
use crate::scene::node::InputSnapshot;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Keyboard {
    #[default]
    Text,
    /// Digits only.
    Number,
    /// Signed digits with the locale's decimal separator.
    Decimal,
    Email,
    Phone,
    Search,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capitalize {
    #[default]
    None,
    Sentences,
    Words,
    Characters,
}

/// The return key's label and meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReturnKey {
    /// Plain return: inserts a newline.
    #[default]
    Newline,
    Done,
    Go,
    Next,
    Previous,
    Search,
    Send,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PickerKind {
    /// `YYYY-MM-DD`.
    Date,
    /// `HH:MM`.
    Time,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImeConfig {
    pub keyboard: Keyboard,
    /// Masked entry; also implied by password autocomplete tokens.
    pub secure: bool,
    pub multiline: bool,
    pub capitalize: Capitalize,
    /// Spelling suggestions and personalized learning.
    pub suggestions: bool,
    pub return_key: ReturnKey,
    /// Return inserts a newline; shift+return always does in a multiline editor.
    pub return_inserts_newline: bool,
    /// Dismiss the keyboard after a submit.
    pub hide_on_submit: bool,
    /// A date or time editor takes its value from the View's own picker: no keyboard, no IME.
    pub picker: Option<PickerKind>,
    /// HTML autocomplete token; adapters map it to their autofill hint.
    pub auto_complete: Option<String>,
    /// UTF-16 units; core cuts insertions, a mirror may cut early to avoid flicker.
    pub max_length: Option<u32>,
}

pub(super) fn secure(masked: bool, auto_complete: Option<&str>) -> bool {
    masked || matches!(auto_complete, Some("current-password" | "new-password"))
}

impl ImeConfig {
    /// Configurations compare equal exactly when the platform need not restart input.
    pub fn new(input: &InputSnapshot, multiline: bool) -> Self {
        let attributes = &input.attributes;
        let keyboard = match input.keyboard.as_str() {
            "number" => Keyboard::Number,
            "decimal" => Keyboard::Decimal,
            "email" => Keyboard::Email,
            "phone" => Keyboard::Phone,
            "search" => Keyboard::Search,
            _ => Keyboard::Text,
        };
        let auto_complete = attributes.auto_complete.clone();
        let secure = secure(input.secure, auto_complete.as_deref());
        let capitalize = match attributes.auto_capitalize.as_deref() {
            _ if matches!(
                keyboard,
                Keyboard::Number | Keyboard::Decimal | Keyboard::Phone
            ) =>
            {
                Capitalize::None
            }
            Some("sentences" | "on") => Capitalize::Sentences,
            Some("words") => Capitalize::Words,
            Some("characters") => Capitalize::Characters,
            _ => Capitalize::None,
        };
        let newline = multiline && !input.submit_on_enter;
        let hinted = match attributes.enter_key_hint.as_deref() {
            Some("done") => Some(ReturnKey::Done),
            Some("go") => Some(ReturnKey::Go),
            Some("next") => Some(ReturnKey::Next),
            Some("previous") => Some(ReturnKey::Previous),
            Some("search") => Some(ReturnKey::Search),
            Some("send") => Some(ReturnKey::Send),
            _ => None,
        };
        let return_key = match hinted {
            Some(hinted) if !newline => hinted,
            _ if newline => ReturnKey::Newline,
            _ if multiline => ReturnKey::Send,
            _ if keyboard == Keyboard::Search => ReturnKey::Search,
            _ => ReturnKey::Done,
        };
        let picker = match attributes.picker.as_deref() {
            Some("date") => Some(PickerKind::Date),
            Some("time") => Some(PickerKind::Time),
            _ => None,
        };
        Self {
            keyboard,
            secure,
            multiline,
            capitalize,
            suggestions: attributes.spell_check.unwrap_or(true) && !secure,
            return_key,
            return_inserts_newline: newline,
            hide_on_submit: !multiline && keyboard != Keyboard::Search,
            picker,
            auto_complete,
            max_length: attributes.max_length,
        }
    }
}

/// The credential an `autoComplete` token names. System password managers fill and save only
/// the platform's own text inputs, so each platform lays one over every such field: the
/// focused field's native input takes the keyboard, the core keeps the text. A platform syncs
/// what the native input holds back as a whole-value edit and forwards Return to the core.
/// A submit saves nothing: the page may refuse it. See [`autofillable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Credential {
    Username,
    Password,
    NewPassword,
}

impl Credential {
    pub fn of(token: Option<&str>) -> Option<Self> {
        match token? {
            "username" => Some(Self::Username),
            "current-password" => Some(Self::Password),
            "new-password" => Some(Self::NewPassword),
            _ => None,
        }
    }
}

/// One credential field of a frame, for the platform's native input over it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialField {
    pub id: String,
    pub kind: Credential,
    /// Page logical pixels: x, y, width, height.
    pub rect: [f32; 4],
    pub value: String,
    /// The core's editor focus: the native input holds the keyboard while it is set.
    pub focused: bool,
    pub secure: bool,
    pub enter: ReturnKey,
    pub capitalize: Capitalize,
}

/// The credential fields among `nodes`, in tree order. A disabled one is there too: a form
/// disabled while it submits has not left, and taking its native inputs away would offer to save.
pub fn credential_fields(nodes: &[crate::scene::node::NodeSnapshot]) -> Vec<CredentialField> {
    nodes
        .iter()
        .filter_map(|node| {
            let input = node.input.as_ref()?;
            let kind = Credential::of(input.ime.auto_complete.as_deref())?;
            Some(CredentialField {
                id: node.identity.to_string(),
                kind,
                rect: node.bounds,
                value: input
                    .edit
                    .as_ref()
                    .map_or_else(|| input.value.clone(), |e| e.text.clone()),
                focused: input.edit_token.is_some(),
                secure: input.ime.secure,
                enter: input.ime.return_key,
                capitalize: input.ime.capitalize,
            })
        })
        .collect()
}

/// Whether `nodes` hold a field the system can fill. One that is disabled or scrolled away
/// counts. Once the last one leaves the page the entry is over, whatever it was for, and the
/// system may offer to save it.
pub fn autofillable(nodes: &[crate::scene::node::NodeSnapshot]) -> bool {
    nodes
        .iter()
        .filter_map(|node| node.input.as_ref()?.ime.auto_complete.as_deref())
        .any(|token| !matches!(token, "on" | "off"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::node::EditorAttributes;

    fn input(keyboard: &str, attributes: EditorAttributes) -> InputSnapshot {
        InputSnapshot {
            display: None,
            value: String::new(),
            placeholder: String::new(),
            secure: false,
            keyboard: keyboard.into(),
            input_filter: None,
            auto_focus: false,
            submit_on_enter: false,
            enabled: true,
            on_input: None,
            on_submit: None,
            on_paste: None,
            hears_history: false,
            hears_copy: [false; 2],
            hears_select_all: false,
            attributes,
            edit: None,
            edit_token: None,
            geometry: None,
            scroll_offset: [0.0; 2],
            scrolled: false,
            ime: Default::default(),
            raise_keyboard: false,
            show_picker: false,
        }
    }

    #[test]
    fn return_key_follows_the_hint_unless_return_must_insert_a_newline() {
        let hint = |hint: &str| EditorAttributes {
            enter_key_hint: Some(hint.into()),
            ..Default::default()
        };
        assert_eq!(
            ImeConfig::new(&input("text", hint("go")), false).return_key,
            ReturnKey::Go
        );
        assert_eq!(
            ImeConfig::new(&input("text", hint("enter")), false).return_key,
            ReturnKey::Done
        );
        assert_eq!(
            ImeConfig::new(&input("search", Default::default()), false).return_key,
            ReturnKey::Search
        );
        let notes = ImeConfig::new(&input("text", hint("send")), true);
        assert_eq!(notes.return_key, ReturnKey::Newline);
        assert!(notes.return_inserts_newline && !notes.hide_on_submit);
        let mut chat = input("text", hint("send"));
        chat.submit_on_enter = true;
        let chat = ImeConfig::new(&chat, true);
        assert_eq!(chat.return_key, ReturnKey::Send);
        assert!(!chat.return_inserts_newline);
        let mut plain = input("text", Default::default());
        plain.submit_on_enter = true;
        assert_eq!(ImeConfig::new(&plain, true).return_key, ReturnKey::Send);
    }

    #[test]
    fn single_line_submit_hides_the_keyboard_except_for_search() {
        assert!(ImeConfig::new(&input("text", Default::default()), false).hide_on_submit);
        assert!(!ImeConfig::new(&input("search", Default::default()), false).hide_on_submit);
    }

    #[test]
    fn password_tokens_mask_and_suppress_suggestions() {
        let config = ImeConfig::new(
            &input(
                "text",
                EditorAttributes {
                    auto_complete: Some("new-password".into()),
                    auto_capitalize: Some("words".into()),
                    ..Default::default()
                },
            ),
            false,
        );
        assert!(config.secure && !config.suggestions);
        assert_eq!(config.capitalize, Capitalize::Words);
        let off = ImeConfig::new(
            &input(
                "text",
                EditorAttributes {
                    spell_check: Some(false),
                    ..Default::default()
                },
            ),
            false,
        );
        assert!(!off.secure && !off.suggestions);
        let number = ImeConfig::new(
            &input(
                "number",
                EditorAttributes {
                    auto_capitalize: Some("characters".into()),
                    ..Default::default()
                },
            ),
            false,
        );
        assert_eq!(number.capitalize, Capitalize::None);
        assert_eq!(number.keyboard, Keyboard::Number);
        let decimal = ImeConfig::new(&input("decimal", EditorAttributes::default()), false);
        assert_eq!(decimal.capitalize, Capitalize::None);
        assert_eq!(decimal.keyboard, Keyboard::Decimal);
    }

    #[test]
    fn date_and_time_editors_are_marked_for_the_views_picker() {
        let time = input(
            "time",
            EditorAttributes {
                picker: Some("time".into()),
                ..Default::default()
            },
        );
        assert_eq!(ImeConfig::new(&time, false).picker, Some(PickerKind::Time));
        assert!(
            ImeConfig::new(&input("text", Default::default()), false)
                .picker
                .is_none()
        );
    }

    #[test]
    fn only_credential_tokens_name_a_credential() {
        assert_eq!(Credential::of(Some("username")), Some(Credential::Username));
        assert_eq!(
            Credential::of(Some("current-password")),
            Some(Credential::Password)
        );
        assert_eq!(
            Credential::of(Some("new-password")),
            Some(Credential::NewPassword)
        );
        assert_eq!(Credential::of(Some("one-time-code")), None);
        assert_eq!(Credential::of(Some("email")), None);
        assert_eq!(Credential::of(None), None);
    }
}
