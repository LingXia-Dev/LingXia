//! What opens when a link in the terminal is clicked: only what the host registered.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(feature = "terminal-runtime")]
use std::sync::OnceLock;

#[cfg(feature = "terminal-runtime")]
use lingxia_terminal::TerminalLinkTarget;

/// A URL clicked in the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UrlLink {
    /// In lowercase.
    pub scheme: String,
    pub url: String,
}

/// A file on this machine clicked in the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileLink {
    pub path: PathBuf,
    /// In lowercase, without the dot.
    pub extension: String,
    /// From a `:line[:column]` after the name.
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// A directory on this machine clicked in the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DirectoryLink {
    pub path: PathBuf,
}

type Opener<T> = Arc<dyn Fn(T) + Send + Sync>;

/// The links that can be clicked in the terminal (Cmd on macOS, Ctrl on Windows), from
/// [`HostAddon::install_terminal_links`](crate::HostAddon::install_terminal_links).
///
/// Only what is registered is a link; everything else stays plain text, and the terminal opens
/// nothing by itself. A program chose the text, so an opener must not run what it names.
///
/// Openers run on a thread of their own and may block. Registering a kind twice is an error.
///
/// ```
/// fn links(links: &mut lingxia::terminal::Links) -> Result<(), String> {
///     links.scheme(["https", "http"], |link| println!("{}", link.url))?;
///     links.file_type(["md", "markdown"], |link| println!("{}", link.path.display()))?;
///     links.directory(|link| println!("{}", link.path.display()))
/// }
/// ```
#[derive(Default)]
pub struct Links {
    schemes: HashMap<String, Opener<UrlLink>>,
    file_types: HashMap<String, Opener<FileLink>>,
    directory: Option<Opener<DirectoryLink>>,
}

impl Links {
    /// Links to URLs with these schemes. `file` is not one: a local file is a link by its type.
    pub fn scheme<S: AsRef<str>>(
        &mut self,
        schemes: impl IntoIterator<Item = S>,
        open: impl Fn(UrlLink) + Send + Sync + 'static,
    ) -> Result<(), String> {
        register(
            &mut self.schemes,
            "scheme",
            schemes,
            Arc::new(open),
            |name| {
                if name == "file" {
                    return Err("'file' is not a scheme to register; use file_type".to_string());
                }
                let valid = name.len() >= 2
                    && name.starts_with(|ch: char| ch.is_ascii_lowercase())
                    && name
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '.' | '-'));
                valid.then_some(()).ok_or_else(|| {
                    format!("'{name}' is not a URL scheme; write it as in \"https\"")
                })
            },
        )
    }

    /// Links to files with these extensions, written without the dot.
    pub fn file_type<S: AsRef<str>>(
        &mut self,
        extensions: impl IntoIterator<Item = S>,
        open: impl Fn(FileLink) + Send + Sync + 'static,
    ) -> Result<(), String> {
        register(
            &mut self.file_types,
            "file type",
            extensions,
            Arc::new(open),
            |name| {
                let valid = !name.is_empty() && !name.contains(['.', '/', '\\', '*']);
                valid.then_some(()).ok_or_else(|| {
                    format!("'{name}' is not a file extension; write it as in \"md\"")
                })
            },
        )
    }

    /// Links to directories.
    pub fn directory(
        &mut self,
        open: impl Fn(DirectoryLink) + Send + Sync + 'static,
    ) -> Result<(), String> {
        if self.directory.is_some() {
            return Err("directories are already registered".to_string());
        }
        self.directory = Some(Arc::new(open));
        Ok(())
    }

    #[cfg(feature = "terminal-runtime")]
    fn is_empty(&self) -> bool {
        self.schemes.is_empty() && self.file_types.is_empty() && self.directory.is_none()
    }

    #[cfg(feature = "terminal-runtime")]
    fn summary(&self) -> String {
        let mut kinds: Vec<String> = self.schemes.keys().map(|name| format!("{name}:")).collect();
        kinds.extend(self.file_types.keys().map(|name| format!(".{name}")));
        kinds.sort();
        if self.directory.is_some() {
            kinds.push("directories".to_string());
        }
        kinds.join(" ")
    }

    /// The registered opener with what it gets, if this target is a link.
    #[cfg(feature = "terminal-runtime")]
    fn opener(&self, target: &TerminalLinkTarget) -> Option<Box<dyn FnOnce() + Send>> {
        match target {
            TerminalLinkTarget::Url { scheme, url } => {
                let open = self.schemes.get(scheme)?.clone();
                let link = UrlLink {
                    scheme: scheme.clone(),
                    url: url.clone(),
                };
                Some(Box::new(move || open(link)))
            }
            TerminalLinkTarget::File {
                path,
                extension,
                line,
                column,
            } => {
                let extension = extension.as_ref()?;
                let open = self.file_types.get(extension)?.clone();
                let link = FileLink {
                    path: path.clone(),
                    extension: extension.clone(),
                    line: *line,
                    column: *column,
                };
                Some(Box::new(move || open(link)))
            }
            TerminalLinkTarget::Directory { path } => {
                let open = self.directory.clone()?;
                let link = DirectoryLink { path: path.clone() };
                Some(Box::new(move || open(link)))
            }
        }
    }
}

fn register<T, S: AsRef<str>>(
    openers: &mut HashMap<String, Opener<T>>,
    what: &str,
    names: impl IntoIterator<Item = S>,
    open: Opener<T>,
    check: impl Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut any = false;
    for name in names {
        any = true;
        let name = name.as_ref().to_lowercase();
        check(&name)?;
        if openers.contains_key(&name) {
            return Err(format!("{what} '{name}' is already registered"));
        }
        openers.insert(name, open.clone());
    }
    any.then_some(())
        .ok_or_else(|| format!("no {what} was given"))
}

#[cfg(feature = "terminal-runtime")]
static LINKS: OnceLock<Links> = OnceLock::new();

/// Collects what every addon registers and seals it.
#[cfg(feature = "terminal-runtime")]
pub(crate) fn install() -> crate::Result<()> {
    let mut links = Links::default();
    crate::host_addon::run_install_terminal_links(&mut links)
        .map_err(|error| crate::Error::internal(format!("terminal link: {error}")))?;
    if links.is_empty() {
        log::info!("no terminal links: the host registers none (install_terminal_links)");
    } else {
        log::info!("terminal links: {}", links.summary());
    }
    LINKS
        .set(links)
        .map_err(|_| crate::Error::internal("terminal links were already installed"))
}

/// Whether the host registered any, so that a terminal need not look for links otherwise.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn has_links() -> bool {
    LINKS.get().is_some_and(|links| !links.is_empty())
}

/// Whether the host opens this target; if not, the text is no link.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn is_link(target: &TerminalLinkTarget) -> bool {
    LINKS
        .get()
        .is_some_and(|links| links.opener(target).is_some())
}

/// Hands a clicked target to the host. Returns whether it registered this kind.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn open_link(target: &TerminalLinkTarget) -> bool {
    let Some(open) = LINKS.get().and_then(|links| links.opener(target)) else {
        return false;
    };
    if let Err(error) = std::thread::Builder::new()
        .name("lingxia-terminal-open".to_string())
        .spawn(open)
    {
        log::warn!("could not open a terminal link: {error}");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_registered_once_and_in_any_case() {
        let mut links = Links::default();
        links.scheme(["HTTPS", "http"], |_| {}).unwrap();
        assert!(links.scheme(["https"], |_| {}).is_err());
        links.file_type(["md", "Markdown"], |_| {}).unwrap();
        assert!(links.file_type(["MD"], |_| {}).is_err());
        links.directory(|_| {}).unwrap();
        assert!(links.directory(|_| {}).is_err());
    }

    #[test]
    fn a_registration_that_could_never_match_is_refused() {
        let mut links = Links::default();
        for scheme in ["", "c", "https://", "file", "1x"] {
            assert!(links.scheme([scheme], |_| {}).is_err(), "{scheme}");
        }
        for extension in ["", ".md", "*.md", "tar.gz", "*"] {
            assert!(links.file_type([extension], |_| {}).is_err(), "{extension}");
        }
        assert!(links.scheme::<&str>([], |_| {}).is_err());
    }

    #[cfg(feature = "terminal-runtime")]
    #[test]
    fn only_what_is_registered_is_a_link() {
        let (sent, received) = std::sync::mpsc::channel();
        let sent = std::sync::Mutex::new(sent);
        let mut links = Links::default();
        links
            .file_type(["md"], move |link| {
                sent.lock().unwrap().send(link).unwrap();
            })
            .unwrap();
        let file = |extension: Option<&str>| TerminalLinkTarget::File {
            path: "/tmp/README.md".into(),
            extension: extension.map(str::to_string),
            line: Some(12),
            column: None,
        };
        links.opener(&file(Some("md"))).unwrap()();
        assert_eq!(
            received.recv().unwrap(),
            FileLink {
                path: "/tmp/README.md".into(),
                extension: "md".to_string(),
                line: Some(12),
                column: None,
            }
        );
        assert!(links.opener(&file(Some("exe"))).is_none());
        assert!(links.opener(&file(None)).is_none());
        let directory = TerminalLinkTarget::Directory {
            path: "/tmp".into(),
        };
        assert!(links.opener(&directory).is_none());
        let url = TerminalLinkTarget::Url {
            scheme: "https".to_string(),
            url: "https://example.com".to_string(),
        };
        assert!(links.opener(&url).is_none());
    }
}
