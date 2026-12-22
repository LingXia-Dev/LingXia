//! The dialog kinds this crate's OS-UI calls run under
//! `lingxia_platform::dialog_scope::presented`, one const per call site.

use lingxia_platform::dialog_scope::DialogOutcome;
use lingxia_platform::traits::UserChoice;
use lingxia_platform::traits::file::FileDialogFilter;
use serde_json::{Value, json};

pub(crate) const PICK_FILE: &str = "pick.file";
pub(crate) const PICK_FILE_READWRITE: &str = "pick.file.readwrite";
pub(crate) const PICK_SAVE_FILE: &str = "pick.saveFile";
pub(crate) const PICK_DIRECTORY: &str = "pick.directory";
pub(crate) const OPEN_FILE: &str = "openFile";
pub(crate) const PICK_MEDIA: &str = "pick.media";
pub(crate) const PICK_CAPTURE: &str = "pick.capture";
pub(crate) const PICK_CODE: &str = "pick.code";
pub(crate) const SHARE: &str = "share";
pub(crate) const OPEN_EXTERNAL: &str = "openExternal";

/// Every kind some call site presents under.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const SCOPED: &[&str] = &[
    PICK_FILE,
    PICK_FILE_READWRITE,
    PICK_SAVE_FILE,
    PICK_DIRECTORY,
    OPEN_FILE,
    PICK_MEDIA,
    PICK_CAPTURE,
    PICK_CODE,
    SHARE,
    OPEN_EXTERNAL,
];

/// A choice's outcome; `describe` gives the chosen item's name and grant.
pub(crate) fn choice<T>(
    result: &Result<UserChoice<T>, lingxia_error::Error>,
    describe: impl FnOnce(&T) -> (String, String),
) -> DialogOutcome {
    match result {
        Ok(UserChoice::Chosen(chosen)) => {
            let (name, grant) = describe(chosen);
            DialogOutcome::Chosen { name, grant }
        }
        Ok(UserChoice::Dismissed) => DialogOutcome::Dismissed,
        Err(error) => DialogOutcome::failed(error),
    }
}

/// A call that reports no choice (a share sheet, an external open): no shown
/// answer verifies it, so success reads as a choice of nothing.
pub(crate) fn settled<U>(result: &Result<U, lingxia_error::Error>) -> DialogOutcome {
    match result {
        Ok(_) => DialogOutcome::Chosen {
            name: String::new(),
            grant: String::new(),
        },
        Err(error) => DialogOutcome::failed(error),
    }
}

pub(crate) fn first_file_name(files: &[lingxia_platform::traits::file::PickedPath]) -> String {
    files
        .first()
        .and_then(|file| file.name.clone())
        .unwrap_or_default()
}

/// The request as the dev session is told of it, built now, before the call takes what it is
/// built from; a product build never builds it.
#[cfg(feature = "dev")]
pub(crate) fn described(build: impl FnOnce() -> Value) -> Value {
    build()
}

#[cfg(not(feature = "dev"))]
pub(crate) fn described(_build: impl FnOnce() -> Value) -> Value {
    Value::Null
}

pub(crate) fn filters_json(filters: &[FileDialogFilter]) -> Value {
    Value::Array(
        filters
            .iter()
            .map(|filter| json!({ "name": filter.name, "extensions": filter.extensions }))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each call site that raises OS UI, by file.
    const SITES: &[(&str, &str)] = &[
        ("file_handle.rs", include_str!("file_handle.rs")),
        ("fs.rs", include_str!("fs.rs")),
        ("share.rs", include_str!("share.rs")),
        ("surface.rs", include_str!("surface.rs")),
        ("terminal.rs", include_str!("terminal.rs")),
        ("media/scan.rs", include_str!("media/scan.rs")),
        ("media/picker.rs", include_str!("media/picker.rs")),
    ];

    const NAMES: &[(&str, &str)] = &[
        ("PICK_FILE", PICK_FILE),
        ("PICK_FILE_READWRITE", PICK_FILE_READWRITE),
        ("PICK_SAVE_FILE", PICK_SAVE_FILE),
        ("PICK_DIRECTORY", PICK_DIRECTORY),
        ("OPEN_FILE", OPEN_FILE),
        ("PICK_MEDIA", PICK_MEDIA),
        ("PICK_CAPTURE", PICK_CAPTURE),
        ("PICK_CODE", PICK_CODE),
        ("SHARE", SHARE),
        ("OPEN_EXTERNAL", OPEN_EXTERNAL),
    ];

    #[test]
    fn every_answerable_kind_is_presented_in_a_dialog_scope() {
        for kind in lingxia_control_protocol::system_dialog::KINDS {
            assert!(SCOPED.contains(kind), "{kind} has no dialog scope");
        }
        // A kind counts only where a call site passes it to `presented`.
        for (name, kind) in NAMES {
            assert!(SCOPED.contains(kind));
            let used = format!("kinds::{name}");
            let names = |source: &str| {
                source.match_indices(&used).any(|(at, _)| {
                    !source[at + used.len()..]
                        .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                })
            };
            assert!(
                SITES.iter().any(|(_, source)| names(source)
                    && (source.contains("presented(") || source.contains("presented_refusable("))),
                "{kind} ({name}) is not passed to presented() at any call site"
            );
        }
        assert_eq!(NAMES.len(), SCOPED.len());
    }

    /// A pick whose result is a grant the app keeps must give a refused one back,
    /// so its call site is `presented_refusable`, never `presented`.
    #[test]
    fn a_kept_grant_is_presented_refusably() {
        let source = include_str!("file_handle.rs");
        for name in ["PICK_FILE_READWRITE", "PICK_SAVE_FILE"] {
            let used = format!("kinds::{name},");
            let at = source
                .find(&used)
                .unwrap_or_else(|| panic!("{name} has no call site"));
            let call = source[..at].rfind("presented").expect("a presented call");
            assert!(
                source[call..at].starts_with("presented_refusable("),
                "{name} is presented without a refusal path"
            );
            assert_eq!(source.matches(&used).count(), 1, "{name}: one call site");
        }
    }
}
