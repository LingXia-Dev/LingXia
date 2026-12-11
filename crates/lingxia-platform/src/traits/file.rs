use lingxia_error::Error;
use std::future::Future;
use std::path::Path;

use super::UserChoice;

#[derive(Debug, Clone)]
pub struct OpenFile {
    pub path: String,
    pub mime_type: Option<String>,
    pub show_menu: Option<bool>,
}

impl OpenFile {
    pub fn is_pdf_like(&self) -> bool {
        self.mime_type
            .as_deref()
            .map(|mime| mime.eq_ignore_ascii_case("application/pdf"))
            .unwrap_or(false)
            || Path::new(&self.path)
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub struct FileDialogFilter {
    pub name: Option<String>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PickFiles {
    pub multiple: bool,
    pub filters: Vec<FileDialogFilter>,
    pub title: Option<String>,
    pub start_in: Option<String>,
    /// Key of the WebView whose window owns the dialog; used on Windows.
    pub owner: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PickDirectory {
    pub title: Option<String>,
    pub start_in: Option<String>,
    /// Key of the WebView whose window owns the dialog; used on Windows.
    pub owner: Option<String>,
}

/// One picked item. `name` is the platform display name when the picker
/// reports one; `path` may be an opaque reference whose tail is not a name.
/// `size` is reported only for a reference the core cannot stat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedPath {
    pub path: String,
    pub name: Option<String>,
    pub size: Option<u64>,
}

/// What a file picker answered.
pub type PickedFiles = UserChoice<Vec<PickedPath>>;

impl PickedFiles {
    /// Builds the answer from a native payload: `names` is parallel to
    /// `paths` when present. A length mismatch is a native bug, not a missing
    /// name, so it is an error rather than being truncated.
    pub fn from_wire(
        canceled: bool,
        paths: Vec<String>,
        names: Option<Vec<Option<String>>>,
    ) -> Result<Self, Error> {
        let names = match names {
            Some(names) if names.len() == paths.len() => names,
            Some(names) => {
                return Err(Error::internal(format!(
                    "file dialog returned {} paths but {} names",
                    paths.len(),
                    names.len()
                )));
            }
            None => vec![None; paths.len()],
        };
        if canceled {
            return Ok(Self::Dismissed);
        }
        Ok(Self::Chosen(
            paths
                .into_iter()
                .zip(names)
                .map(|(path, name)| PickedPath {
                    path,
                    name,
                    size: None,
                })
                .collect(),
        ))
    }

    /// Attaches the sizes a native payload reported, parallel to the paths.
    pub fn with_sizes(mut self, sizes: Option<Vec<Option<u64>>>) -> Result<Self, Error> {
        let (Self::Chosen(entries), Some(sizes)) = (&mut self, sizes) else {
            return Ok(self);
        };
        if sizes.len() != entries.len() {
            return Err(Error::internal(format!(
                "file dialog returned {} paths but {} sizes",
                entries.len(),
                sizes.len()
            )));
        }
        for (entry, size) in entries.iter_mut().zip(sizes) {
            entry.size = size;
        }
        Ok(self)
    }

    /// A folder picker answers one entry; any other count is a native bug.
    pub fn into_directory(self) -> Result<UserChoice<PickedPath>, Error> {
        match self {
            Self::Dismissed => Ok(UserChoice::Dismissed),
            Self::Chosen(entries) => match <[PickedPath; 1]>::try_from(entries) {
                Ok([entry]) => Ok(UserChoice::Chosen(entry)),
                Err(_) => Err(Error::internal(
                    "pick.directory invalid payload: non-canceled result must include exactly one path",
                )),
            },
        }
    }
}

pub trait Files: Send + Sync + 'static {
    /// Shows the file inside the app.
    fn preview_file(&self, request: OpenFile) -> impl Future<Output = Result<(), Error>> + Send;

    /// Hands the file to another app.
    fn open_in_other_app(
        &self,
        request: OpenFile,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn reveal_in_file_manager(&self, path: &Path)
    -> impl Future<Output = Result<(), Error>> + Send;

    fn pick_files(
        &self,
        request: PickFiles,
    ) -> impl Future<Output = Result<PickedFiles, Error>> + Send;

    fn pick_directory(
        &self,
        request: PickDirectory,
    ) -> impl Future<Output = Result<UserChoice<PickedPath>, Error>> + Send;

    /// Copies a session-granted platform file reference (`content://`, `datashare://`,
    /// `file://docs/...`) into `dest`, stopping if it exceeds `max_bytes`.
    fn read_file_reference(
        &self,
        reference: &str,
        dest: &Path,
        max_bytes: Option<u64>,
    ) -> impl Future<Output = Result<u64, Error>> + Send {
        let _ = (reference, dest, max_bytes);
        async {
            Err(Error::not_supported(
                "reading platform file references is not supported on this platform",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> Vec<String> {
        vec!["/a/one.txt".into(), "/b/two.txt".into()]
    }

    fn entries(choice: PickedFiles) -> Vec<PickedPath> {
        choice.chosen().expect("chosen")
    }

    #[test]
    fn from_wire_zips_names_with_paths() {
        let entries = entries(
            PickedFiles::from_wire(false, paths(), Some(vec![Some("One.txt".into()), None]))
                .unwrap(),
        );
        assert_eq!(entries[0].name.as_deref(), Some("One.txt"));
        assert_eq!(entries[1].path, "/b/two.txt");
        assert_eq!(entries[1].name, None);
    }

    #[test]
    fn from_wire_without_names_leaves_every_name_unset() {
        let entries = entries(PickedFiles::from_wire(false, paths(), None).unwrap());
        assert!(entries.iter().all(|entry| entry.name.is_none()));
    }

    #[test]
    fn from_wire_rejects_a_names_length_mismatch() {
        assert!(PickedFiles::from_wire(false, paths(), Some(vec![None])).is_err());
    }

    #[test]
    fn a_canceled_payload_is_dismissed_whatever_paths_it_carries() {
        let choice = PickedFiles::from_wire(true, paths(), None).unwrap();
        assert!(choice.chosen().is_none());
    }

    #[test]
    fn sizes_must_match_and_a_dismissal_ignores_them() {
        let chosen = PickedFiles::from_wire(false, paths(), None).unwrap();
        let sized = entries(
            chosen
                .clone()
                .with_sizes(Some(vec![Some(3), None]))
                .unwrap(),
        );
        assert_eq!(sized[0].size, Some(3));
        assert!(chosen.with_sizes(Some(vec![Some(3)])).is_err());
        let dismissed = PickedFiles::Dismissed
            .with_sizes(Some(vec![Some(1)]))
            .unwrap();
        assert!(dismissed.chosen().is_none());
    }

    #[test]
    fn a_directory_answer_has_exactly_one_entry() {
        let one = PickedFiles::from_wire(false, vec!["/d".into()], None).unwrap();
        assert_eq!(one.into_directory().unwrap().chosen().unwrap().path, "/d");
        let two = PickedFiles::from_wire(false, paths(), None).unwrap();
        assert!(two.into_directory().is_err());
        assert!(PickedFiles::Chosen(vec![]).into_directory().is_err());
        assert_eq!(
            PickedFiles::Dismissed.into_directory().unwrap(),
            UserChoice::Dismissed
        );
    }
}
