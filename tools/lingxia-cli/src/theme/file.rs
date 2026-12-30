pub use lingxia_theme::reader::file::*;
use lingxia_theme::reader::json;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The files a theme is read from, its own first, then each it starts from.
#[derive(Debug, Default)]
pub struct Chain {
    pub themes: Vec<Theme>,
    /// How a message names each file.
    pub shown: Vec<String>,
    pub paths: Vec<PathBuf>,
    pub faults: Vec<Fault>,
    /// Whether every file could be read, so that what the theme lacks is known.
    pub whole: bool,
}

/// `path` without `.` and inner `..`.
fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(tidy.components().next_back(), Some(Component::Normal(_))) =>
            {
                tidy.pop();
            }
            part => tidy.push(part),
        }
    }
    tidy
}

/// `path` as a message shows it: from here when it is below here.
pub fn shown(path: &Path) -> String {
    let path = tidy(path);
    let here = std::env::current_dir().ok();
    let short = here.and_then(|here| path.strip_prefix(here).ok().map(Path::to_path_buf));
    short
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

/// Reads the file at `path` and those it starts from.
pub fn chain(path: &Path, owner: Owner) -> Chain {
    let mut chain = Chain {
        whole: true,
        ..Chain::default()
    };
    let mut real: Vec<PathBuf> = Vec::new();
    // What each file starts from, with its line.
    let mut links: Vec<(At, String)> = Vec::new();
    let mut next = path.to_path_buf();
    let broken = loop {
        let file = chain.paths.len();
        let key = fs::canonicalize(&next).unwrap_or_else(|_| next.clone());
        if let Some(back) = real.iter().position(|read| *read == key) {
            let (at, written) = &links[back];
            let text = if back + 1 == file {
                format!("extends {written}, which is this file")
            } else {
                format!(
                    "extends {written}, which leads back to {}",
                    chain.shown[back]
                )
            };
            break Some(Fault { at: *at, text });
        }
        let folder = next.is_dir();
        let text = fs::read_to_string(&next);
        let unreadable = |error: &std::io::Error| error.kind() == std::io::ErrorKind::InvalidData;
        chain.paths.push(next.clone());
        chain.shown.push(shown(&next));
        real.push(key);
        let text = match (text, links.last()) {
            (Ok(text), _) => text,
            (Err(error), _) if unreadable(&error) => {
                let at = At { file, line: 1 };
                let text = "cannot be read: save the file as UTF-8".to_owned();
                break Some(Fault { at, text });
            }
            (Err(_), Some((at, written))) => {
                let text = if folder {
                    let folder = written.trim_end_matches('/');
                    format!(
                        r#"extends {written}, which is a folder; name a file, such as "{folder}/brand.json""#
                    )
                } else {
                    format!(
                        "extends {written}, but there is no such file (looked for {})",
                        shown(&next)
                    )
                };
                break Some(Fault { at: *at, text });
            }
            (Err(error), None) => {
                let at = At { file, line: 1 };
                let text = format!("cannot be read: {error}");
                break Some(Fault { at, text });
            }
        };
        let root = match json::parse(&text) {
            Ok(root) => root,
            Err((line, why)) => {
                let at = At { file, line };
                break Some(Fault { at, text: why });
            }
        };
        let (theme, extends) = read_file(&root, owner, file, &mut chain.faults);
        chain.whole &= !theme.broken.contains("extends");
        chain.themes.push(theme);
        let Some((written, line)) = extends else {
            break None;
        };
        let dir = next.parent().unwrap_or(Path::new(""));
        next = tidy(&dir.join(&written));
        links.push((At { file, line }, written));
    };
    if let Some(fault) = broken {
        chain.whole = false;
        chain.faults.push(fault);
    }
    chain
}
