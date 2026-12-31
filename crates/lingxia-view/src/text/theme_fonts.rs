//! The font files a theme names, open once in the process while a page draws in them.
use crate::layout::Renderer;
use parley::fontique::{Blob, FamilyId, FontInfoOverride, FontStyle, FontWeight, FontWidth};
use peniko::WeakBlob;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// What `sans`, `serif` or `mono` draws in ahead of the platform's fonts.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    /// A family the page declares with `@font-face`.
    Declared(Arc<str>),
    /// Files of this device, in the order a character is looked up in.
    Files(Vec<Arc<str>>),
}

/// The faces of `sans`, `serif` and `mono`; `None` is the platform's.
pub type Faces = [Option<Face>; 3];

/// What a page's collection holds of its theme, to take it out again.
#[derive(Default)]
pub(crate) struct Worn {
    names: Vec<Arc<str>>,
    fonts: Vec<(FamilyId, FontWidth, FontStyle, FontWeight)>,
}

struct Open {
    path: PathBuf,
    data: WeakBlob<u8>,
}

static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());
/// The files said to be of no use: every page that opens would say it again.
static REFUSED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Begins the names of a theme's fonts, which no font, page or other theme can have.
const MARK: char = '\u{1}';
static NAMES: AtomicU64 = AtomicU64::new(0);

/// The font at `path`, the same data for everyone who has it open. Files are named by their
/// content, so another one of that name is looked into and shared when it is the same.
fn open(path: &Path) -> std::io::Result<Blob<u8>> {
    let mut own: Option<Blob<u8>> = None;
    let mut compared: Vec<Blob<u8>> = Vec::new();
    loop {
        let namesakes: Vec<Blob<u8>> = {
            let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
            open.retain(|one| one.data.upgrade().is_some());
            let known = open.iter().find(|one| one.path == path);
            if let Some(data) = known.and_then(|one| one.data.upgrade()) {
                return Ok(data);
            }
            let namesakes: Vec<_> = open
                .iter()
                .filter(|one| one.path.file_name() == path.file_name())
                .filter_map(|one| one.data.upgrade())
                .filter(|one| compared.iter().all(|known| known.id() != one.id()))
                .collect();
            if let (Some(data), true) = (&own, namesakes.is_empty()) {
                open.push(Open {
                    path: path.to_owned(),
                    data: data.downgrade(),
                });
                return Ok(data.clone());
            }
            namesakes
        };
        // Whole files are read here, so never under the lock; who came meanwhile is looked at next.
        let data = match own.take() {
            Some(data) => data,
            None => super::fonts::map_face_file(&std::fs::File::open(path)?)
                .ok_or_else(|| std::io::Error::other("the file cannot be mapped"))?,
        };
        let same = namesakes.iter().find(|one| one.data() == data.data());
        own = Some(same.cloned().unwrap_or(data));
        compared.extend(namesakes);
    }
}

/// Whether `family` is of a theme's files, and not one a page declares.
pub(crate) fn is_of_theme(family: &str) -> bool {
    family.starts_with(MARK)
}

/// Whether some page still has the font at `path` open.
#[cfg(test)]
pub(crate) fn is_open(path: &Path) -> bool {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.iter()
        .any(|one| one.path == path && one.data.upgrade().is_some())
}

impl Renderer {
    /// Draws `sans`, `serif` and `mono` in `faces` from now on. Text shaped before is the
    /// caller's to shape again.
    pub(crate) fn wear(&mut self, faces: &Faces) {
        self.undress();
        for (slot, face) in faces.iter().enumerate() {
            self.theme_families[slot] = match face {
                None => None,
                Some(Face::Declared(name)) => Some(name.clone()),
                Some(Face::Files(files)) => self.register(files),
            };
        }
    }

    fn undress(&mut self) {
        let worn = std::mem::take(&mut self.worn);
        for name in worn.names {
            self.font_faces.remove(&*name);
        }
        for (family, width, style, weight) in worn.fonts {
            let fonts = &mut self.fonts.collection;
            fonts.unregister_font(family, width, style, weight);
        }
    }

    /// The name the slot asks `font_faces` for; `None`, the platform's fonts, unless every one
    /// of `files` can be drawn.
    fn register(&mut self, files: &[Arc<str>]) -> Option<Arc<str>> {
        // Files of one family are its weights and styles, or parts of its characters.
        let mut families: Vec<(String, Vec<Blob<u8>>)> = Vec::new();
        for path in files {
            let data = match open(Path::new(&**path)) {
                Ok(data) => data,
                Err(error) => return refuse(path, &error.to_string()),
            };
            let Some(family) = super::fonts::family_of(data.data(), 0) else {
                return refuse(path, "it is not a font, or is damaged");
            };
            match families.iter_mut().find(|(name, _)| *name == family) {
                Some((_, fonts)) => fonts.push(data),
                None => families.push((family, vec![data])),
            }
        }
        let name = |part: usize| {
            let count = NAMES.fetch_add(1, Ordering::Relaxed);
            format!("{MARK}theme {count}.{part}")
        };
        let mut faces = Vec::new();
        for (part, (_, fonts)) in families.into_iter().enumerate() {
            let private = name(part);
            for data in fonts {
                let registered = self.fonts.collection.register_fonts(
                    data,
                    Some(FontInfoOverride {
                        family_name: Some(&private),
                        width: None,
                        style: None,
                        weight: None,
                        axes: None,
                    }),
                );
                for (family, infos) in &registered {
                    self.worn.fonts.extend(
                        infos
                            .iter()
                            .map(|info| (*family, info.width(), info.style(), info.weight())),
                    );
                }
                if registered.is_empty() {
                    return refuse(&files.join(", "), "it has no characters");
                }
            }
            faces.push(private);
        }
        let slot: Arc<str> = name(0).into();
        self.font_faces.insert(slot.to_string(), faces);
        self.worn.names.push(slot.clone());
        Some(slot)
    }
}

/// Says once that a theme's font is left for the platform's.
fn refuse(path: &str, why: &str) -> Option<Arc<str>> {
    let mut refused = REFUSED.lock().unwrap_or_else(PoisonError::into_inner);
    if !refused.iter().any(|known| known == path) {
        log::error!(
            target: "lingxia_view",
            "VIEW_FONT: the theme's font {path} is not used: {why}; text is drawn in the system's"
        );
        refused.push(path.to_owned());
    }
    None
}

#[cfg(test)]
#[path = "theme_fonts_tests.rs"]
mod tests;
