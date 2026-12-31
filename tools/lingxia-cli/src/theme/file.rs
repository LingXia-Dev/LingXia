use lingxia_theme::Font;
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
    /// Every font file named, one that is missing included.
    pub fonts: Vec<PathBuf>,
    pub faults: Vec<Fault>,
    /// What the build leaves out, in whole lines.
    pub notes: Vec<String>,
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
        let dir = next.parent().unwrap_or(Path::new("")).to_path_buf();
        chain.fonts.extend(named_fonts(&theme, &dir));
        chain.whole &= !theme.broken.contains("extends");
        chain.themes.push(theme);
        let Some((written, line)) = extends else {
            break None;
        };
        next = tidy(&dir.join(&written));
        links.push((At { file, line }, written));
    };
    if let Some(fault) = broken {
        chain.whole = false;
        chain.faults.push(fault);
    }
    if owner == Owner::Lxapp {
        leave_fonts(path, &real, &links, &mut chain);
    }
    find_fonts(path, owner, &mut chain);
    chain
}

/// The path from here of each font file `theme`, a file in `dir`, writes.
fn named_fonts<'a>(theme: &'a Theme, dir: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
    (theme.font.iter().flatten())
        .flat_map(|face| face.font.files())
        .filter_map(move |file| match file {
            Source::Path(path) => Some(tidy(&dir.join(path))),
            Source::Packed(_) => None,
        })
}

/// What has to hold the fonts of the theme at `path`: the lxapp's folder, or the host project.
fn project_of(path: &Path, owner: Owner) -> PathBuf {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = path.parent().unwrap_or(Path::new(""));
    if owner == Owner::Lxapp {
        return dir.to_path_buf();
    }
    let config = |dir: &&Path| dir.join(crate::config::HOST_CONFIG_FILE).is_file();
    let themes = || {
        dir.file_name()
            .is_some_and(|name| name == super::HOST_THEMES_DIR)
            .then(|| dir.parent())
            .flatten()
    };
    (path.ancestors().skip(1).find(config))
        .or_else(themes)
        .unwrap_or(dir)
        .to_path_buf()
}

/// Has every font file go by its path from here. One that is missing, or that lies outside the
/// project of the theme at `path` once links are followed, is a fault.
fn find_fonts(path: &Path, owner: Owner, chain: &mut Chain) {
    let project = project_of(path, owner);
    for (theme, from) in chain.themes.iter_mut().zip(&chain.paths) {
        let dir = from.parent().unwrap_or(Path::new(""));
        for (slot, face) in SLOTS.into_iter().zip(&mut theme.font) {
            let Some(Face {
                font: Font::Files(files),
                at,
            }) = face
            else {
                continue;
            };
            let before = chain.faults.len();
            for (file, at) in files.iter_mut().zip(at) {
                let Source::Path(written) = file else {
                    continue;
                };
                let path = tidy(&dir.join(&*written));
                let real = fs::canonicalize(&path).ok().filter(|real| real.is_file());
                let why = match real {
                    None => Some("does not exist".to_owned()),
                    Some(real) if real.starts_with(&project) => None,
                    Some(_) => Some(format!(
                        "lies outside the {}, links followed; copy the font into it",
                        match owner {
                            Owner::Lxapp => "folder of the lxapp",
                            Owner::Host => "project of the app",
                        }
                    )),
                };
                if let Some(why) = why {
                    chain.faults.push(Fault {
                        at: *at,
                        text: format!("font.{slot}: {written} {why}"),
                    });
                }
                *written = path.to_string_lossy().into_owned();
            }
            if chain.faults.len() > before {
                *face = None;
            }
        }
    }
}

/// An lxapp carries no font of a theme outside its folder: where such a theme writes files, the
/// key counts as not written, by it and by those it starts from. `real` is where each file lies
/// once links are followed.
fn leave_fonts(path: &Path, real: &[PathBuf], links: &[(At, String)], chain: &mut Chain) {
    let root = project_of(path, Owner::Lxapp);
    for at in 1..chain.themes.len() {
        if real[at].starts_with(&root) {
            continue;
        }
        for (slot, name) in SLOTS.into_iter().enumerate() {
            let files =
                |face: &Option<Face>| matches!(face, Some(face) if face.font != Font::System);
            if !files(&chain.themes[at].font[slot]) {
                continue;
            }
            if chain.themes[..at]
                .iter()
                .all(|theme| theme.font[slot].is_none())
            {
                chain.notes.push(format!(
                    "{}: font.{name} from {} is not packed; pages use the host's font",
                    chain.shown[0],
                    links[at - 1].1
                ));
            }
            for theme in &mut chain.themes[at..] {
                theme.font[slot] = None;
            }
        }
    }
}
