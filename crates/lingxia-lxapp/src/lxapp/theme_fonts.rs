//! The font files behind the names a theme carries: an lxapp's from its own package, the host's
//! from the app's, as paths a View on this device can map.

use super::{LINGXIA_DIR, Platform};
use lingxia_platform::traits::prelude::*;
use lingxia_theme::{FONTS_DIR, Font, Fonts, Pack, PackedFont, Worn};
use ring::digest::{Context, SHA256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

/// Copies never to be had: the font is absent or damaged where it comes from.
static REFUSED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
/// Files an error has named, each once.
static SAID: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
/// Copies a page is drawn without until they are there.
static OWED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
/// A lock for each file, so two pages opening together copy a font once and neither waits for
/// another font. Never taken by [`wear`].
static COPYING: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
/// The directories of copies this process draws from, which [`leave`] spares.
static WORN: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
/// Ends the name of a file this process is still writing.
static PART: LazyLock<String> = LazyLock::new(|| format!(".{}.part", uuid::Uuid::new_v4()));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

const HOST: &str = "host";

fn copying(copy: &Path) -> Arc<Mutex<()>> {
    lock(&COPYING).entry(copy.to_owned()).or_default().clone()
}

/// Where the fonts of one theme come from.
pub(super) struct Shelf {
    /// Names its directory of copies, and the theme in a log line.
    id: String,
    place: Place,
}

enum Place {
    /// In the app package, under this directory of it.
    Package(String),
    /// Installed on disk, mapped where they are.
    Installed(PathBuf),
    /// On disk where a build may write at any time, so only a copy is mapped.
    Built(PathBuf),
}

impl Shelf {
    fn host() -> Self {
        Self {
            id: HOST.to_owned(),
            place: Place::Package(FONTS_DIR.to_owned()),
        }
    }

    /// `kind` keeps an lxapp's copies apart from the host's and a plugin's, whatever its id.
    pub(super) fn packaged(appid: &str) -> Self {
        Self {
            id: format!("app-{}", urlencoding::encode(appid)),
            place: Place::Package(format!("{appid}/{FONTS_DIR}")),
        }
    }

    pub(super) fn folder(kind: &str, id: &str, dir: &Path, built: bool) -> Self {
        let dir = dir.join(FONTS_DIR);
        Self {
            id: format!("{kind}-{}", urlencoding::encode(id)),
            place: if built {
                Place::Built(dir)
            } else {
                Place::Installed(dir)
            },
        }
    }

    /// Out of the reach of lxapps, and disposable: a lost copy is made again.
    fn copies(&self, platform: &Platform) -> PathBuf {
        copies_of(platform).join(&self.id)
    }
}

fn copies_of(platform: &Platform) -> PathBuf {
    platform.app_cache_dir().join(LINGXIA_DIR).join(FONTS_DIR)
}

/// A font to copy before a page can draw in it.
pub(super) struct Missing {
    shelf: Arc<Shelf>,
    name: PackedFont,
    /// Every font of the same theme; copies of others are stale.
    keep: Arc<HashSet<PackedFont>>,
}

/// The theme a page wears: `own` over the fonts of the host's theme, or the host's whole. A font
/// not on this device is the system's. Reads no font; what has to be copied first is returned.
pub(super) fn wear(
    platform: &Platform,
    own: Option<(String, Shelf)>,
) -> (Option<Worn>, Vec<Missing>) {
    wear_over(platform, lingxia_host_config::host_theme_pack(), own)
}

fn wear_over(
    platform: &Platform,
    host: Option<Arc<str>>,
    own: Option<(String, Shelf)>,
) -> (Option<Worn>, Vec<Missing>) {
    let mut missing = Vec::new();
    let host = host.and_then(|text| read(&text, HOST));
    let Some((text, shelf)) = own else {
        let worn = host.map(|pack| {
            let keep = names(&pack.font);
            let fonts = on_device(platform, &pack.font, keep, Shelf::host(), &mut missing);
            Worn::new(pack, fonts)
        });
        return (worn, missing);
    };
    let pack = read(&text, &shelf.id).unwrap_or_else(lingxia_theme::default_pack);
    let host = host.map(|pack| pack.font).unwrap_or_default();
    let own = pack.font.clone();
    let pack = lingxia_theme::with_host_fonts(pack, &host);
    // Only what the page takes from the host: it waits for no other font.
    let mut taken = pack.font.clone();
    for (slot, own) in taken.slots_mut().into_iter().zip(own.slots()) {
        if own.is_some() {
            *slot = None;
        }
    }
    let own = on_device(platform, &own, names(&own), shelf, &mut missing);
    let taken = on_device(platform, &taken, names(&host), Shelf::host(), &mut missing);
    let fonts = Fonts {
        sans: own.sans.or(taken.sans),
        serif: own.serif.or(taken.serif),
        mono: own.mono.or(taken.mono),
    };
    (Some(Worn::new(pack, fonts)), missing)
}

fn names(fonts: &Fonts) -> HashSet<PackedFont> {
    fonts.files().cloned().collect()
}

/// The pack `text` is. One that is none is said once for `of`, and LingXia's is worn.
fn read(text: &str, of: &str) -> Option<Pack> {
    serde_json::from_str(text)
        .inspect_err(|error| {
            if lock(&SAID).insert(PathBuf::from(format!("{of}?{error}"))) {
                crate::warn!("the theme of {of} cannot be read: {error}; LingXia's is used");
            }
        })
        .ok()
}

/// The files of `fonts`; `keep` is every font of the theme they are of.
fn on_device(
    platform: &Platform,
    fonts: &Fonts,
    keep: HashSet<PackedFont>,
    shelf: Shelf,
    missing: &mut Vec<Missing>,
) -> Fonts<PathBuf> {
    let (shelf, keep) = (Arc::new(shelf), Arc::new(keep));
    if fonts.files().next().is_some() {
        lock(&WORN).insert(shelf.copies(platform));
    }
    let mut look_up = |font: &Font| {
        let mut paths = Vec::with_capacity(font.files().len());
        for name in font.files() {
            match find(platform, &shelf, name) {
                Found::Here(path) => paths.push(path),
                Found::ToCopy => missing.push(Missing {
                    shelf: shelf.clone(),
                    name: name.clone(),
                    keep: keep.clone(),
                }),
                Found::Nowhere => {}
            }
        }
        // All or nothing: a list with a hole would mix faces nobody chose.
        if paths.is_empty() || paths.len() != font.files().len() {
            Font::System
        } else {
            Font::Files(paths)
        }
    };
    let [sans, serif, mono] = fonts.slots().map(|font| font.map(&mut look_up));
    Fonts { sans, serif, mono }
}

enum Found {
    Here(PathBuf),
    ToCopy,
    Nowhere,
}

fn find(platform: &Platform, shelf: &Shelf, name: &PackedFont) -> Found {
    let copy = shelf.copies(platform).join(name.as_str());
    let file = match &shelf.place {
        Place::Package(dir) => match platform.asset_file(&format!("{dir}/{name}")) {
            Some(file) => return Found::Here(file),
            None => None,
        },
        Place::Installed(dir) => {
            let file = dir.join(name.as_str());
            if file.is_file() {
                return Found::Here(file);
            }
            Some(file)
        }
        Place::Built(dir) => Some(dir.join(name.as_str())).filter(|file| !file.is_file()),
    };
    if copy.is_file() {
        return Found::Here(copy);
    }
    #[cfg(feature = "dev")]
    if let Some(file) = dev::received(platform, shelf, name) {
        return Found::Here(file);
    }
    if lock(&REFUSED).contains(&copy) {
        Found::Nowhere
    } else if let Some(file) = file {
        say(&file, shelf, &format!("{name} is missing"));
        Found::Nowhere
    } else {
        Found::ToCopy
    }
}

fn say(file: &Path, shelf: &Shelf, why: &str) {
    if lock(&SAID).insert(file.to_owned()) {
        crate::error!(
            "theme font of {}: {why}; the system's font is used",
            shelf.id
        );
    }
}

/// Copies what [`wear`] missed. Reads whole fonts: never on a UI thread.
pub(super) fn copy(platform: &Platform, missing: &[Missing]) {
    for one in missing {
        let Missing { shelf, name, .. } = one;
        let dir = shelf.copies(platform);
        let copy = dir.join(name.as_str());
        let copying = copying(&copy);
        let _copying = lock(&copying);
        // The same font of another key, or of a page that opened at the same time.
        if copy.is_file() || lock(&REFUSED).contains(&copy) {
            continue;
        }
        match &shelf.place {
            Place::Package(from) => {
                let asset = platform.read_asset(&format!("{from}/{name}"));
                let asset = asset.map_err(|error| match error.is("E_NOT_FOUND") {
                    true => io::Error::new(ErrorKind::NotFound, error),
                    false => io::Error::other(error),
                });
                copy_from(asset, one, &dir);
            }
            Place::Built(from) | Place::Installed(from) => {
                copy_from(fs::File::open(from.join(name.as_str())), one, &dir);
            }
        }
    }
}

/// Copies `font` into `dir` from its opened source, or says why not. The caller holds the
/// [`copying`] lock.
fn copy_from(source: io::Result<impl Read>, font: &Missing, dir: &Path) {
    let Missing { shelf, name, keep } = font;
    // Only a source that is absent or damaged stays so. Anything else, such as a full disk or a
    // cache cleared meanwhile, may pass: the next page tries again.
    let (error, lasting) = match source.map(|source| store(source, name, dir)) {
        // A font the person's own theme leaves out is still one of the product's.
        Ok(Ok(())) if shelf.id == HOST => return sweep(dir, &(&**keep | &host_names())),
        Ok(Ok(())) => return sweep(dir, keep),
        Ok(Err(error)) => {
            let damaged = error.kind() == ErrorKind::InvalidData;
            (error, damaged)
        }
        Err(error) => {
            let absent = error.kind() == ErrorKind::NotFound;
            (error, absent)
        }
    };
    let copy = dir.join(name.as_str());
    if lasting {
        lock(&REFUSED).insert(copy.clone());
    }
    say(&copy, shelf, &format!("{name}: {error}"));
}

/// `from` as `name` in `dir`, whole and with the contents its name promises (else
/// [`ErrorKind::InvalidData`]), or not at all. The caller holds the [`copying`] lock.
fn store(mut from: impl Read, name: &PackedFont, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let part = dir.join(format!("{name}{}", *PART));
    let written = (|| -> io::Result<()> {
        let mut file = fs::File::create(&part)?;
        let mut digest = Context::new(&SHA256);
        let mut buffer = vec![0; 256 * 1024];
        loop {
            let read = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            digest.update(&buffer[..read]);
            file.write_all(&buffer[..read])?;
        }
        file.sync_all()?;
        let found: String = (digest.finish().as_ref().iter())
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if found != name.sha256() {
            return Err(io::Error::new(ErrorKind::InvalidData, "damaged"));
        }
        fs::rename(&part, dir.join(name.as_str()))
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// Past this, a file another process was writing is one it never finished.
const UNFINISHED: Duration = Duration::from_secs(10 * 60);

/// Drops the copies of `dir` no font in `keep` is. A page still drawing in one has it mapped.
fn sweep(dir: &Path, keep: &HashSet<PackedFont>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let kept = PackedFont::parse(&name).is_some_and(|font| keep.contains(&font));
        let written = || {
            let modified = entry.metadata().and_then(|file| file.modified());
            modified.is_ok_and(|time| time.elapsed().map_or(true, |age| age < UNFINISHED))
        };
        let writing = name.ends_with(&**PART) || name.ends_with(".part") && written();
        if !kept && !writing {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The theme of [`wear`] now, without its missing fonts; the pages take them once copied.
pub(super) fn now(
    platform: &Arc<Platform>,
    (theme, missing): (Option<Worn>, Vec<Missing>),
) -> Option<Worn> {
    let owed: Vec<_> = {
        let mut owed = lock(&OWED);
        (missing.into_iter())
            .filter(|font| owed.insert(font.shelf.copies(platform).join(font.name.as_str())))
            .collect()
    };
    if !owed.is_empty() {
        let platform = platform.clone();
        std::thread::spawn(move || {
            copy(&platform, &owed);
            let mut arrived = false;
            for font in &owed {
                let file = font.shelf.copies(&platform).join(font.name.as_str());
                arrived |= file.is_file();
                lock(&OWED).remove(&file);
            }
            if arrived {
                super::host_theme::show_again();
            }
        });
    }
    theme
}

/// Copies the host's fonts ahead of the first page, and drops the copies nothing needs any more.
pub(super) fn warm_up(platform: Arc<Platform>) {
    std::thread::spawn(move || {
        let (_, missing) = wear(&platform, None);
        copy(&platform, &missing);
        leave(&platform, &host_names());
    });
}

/// Drops the copies of an earlier release: the host's fonts but `host`, and those of an lxapp that
/// is no longer in the package or draws in others now. A dev session makes its own again.
fn leave(platform: &Platform, host: &HashSet<PackedFont>) {
    for entry in (fs::read_dir(copies_of(platform)).into_iter().flatten()).flatten() {
        let (dir, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        if of_host(&name) {
            sweep(&dir, host);
            continue;
        }
        let keep = (name.strip_prefix("app-"))
            .and_then(|id| urlencoding::decode(id).ok())
            .and_then(|id| packaged_fonts(platform, &id))
            .unwrap_or_default();
        // Held while deleting, so a page cannot begin to draw from the directory meanwhile.
        let worn = lock(&WORN);
        if !worn.contains(&dir) {
            sweep(&dir, &keep);
            if keep.is_empty() {
                let _ = fs::remove_dir(&dir);
            }
        }
    }
}

fn of_host(directory: &str) -> bool {
    directory == HOST || (cfg!(feature = "dev") && directory == "host-dev")
}

/// The fonts of the lxapp `appid` in the app package.
fn packaged_fonts(platform: &Platform, appid: &str) -> Option<HashSet<PackedFont>> {
    let mut theme = String::new();
    let mut asset = platform.read_asset(&format!("{appid}/theme.json")).ok()?;
    asset.read_to_string(&mut theme).ok()?;
    read(&theme, appid).map(|pack| names(&pack.font))
}

/// Whether two host themes name different fonts, which reach pages in a theme of their own too.
pub(super) fn differ(one: Option<&str>, other: Option<&str>) -> bool {
    let fonts = |text: Option<&str>| {
        (text.and_then(|text| read(text, HOST)))
            .map(|pack| pack.font)
            .unwrap_or_default()
    };
    fonts(one) != fonts(other)
}

/// The fonts of the product's theme, and of what the person made of it.
fn host_names() -> HashSet<PackedFont> {
    let themes = [
        super::host_theme::product_pack(),
        lingxia_host_config::host_theme_pack(),
    ];
    (themes.iter().flatten())
        .filter_map(|text| read(text, HOST))
        .flat_map(|pack| names(&pack.font))
        .collect()
}

/// The fonts of a host theme a dev session pushed, which are in no package.
#[cfg(feature = "dev")]
pub(super) mod dev {
    use super::*;

    fn directory(platform: &Platform) -> PathBuf {
        copies_of(platform).join("host-dev")
    }

    pub(super) fn received(
        platform: &Platform,
        shelf: &Shelf,
        name: &PackedFont,
    ) -> Option<PathBuf> {
        (shelf.id == HOST)
            .then(|| directory(platform).join(name.as_str()))
            .filter(|file| file.is_file())
    }

    /// The fonts of the host theme `pack` that have to be fetched. Pages draw without them, and
    /// without a word about it, until [`receive`].
    pub fn absent(platform: &Platform, pack: &str) -> Vec<PackedFont> {
        let shelf = Shelf::host();
        let copies = shelf.copies(platform);
        let names = read(pack, HOST).map(|pack| names(&pack.font));
        (names.into_iter().flatten())
            .filter(|name| match find(platform, &shelf, name) {
                Found::Here(_) => false,
                Found::Nowhere => true,
                Found::ToCopy => {
                    let packaged = platform.read_asset(&format!("{FONTS_DIR}/{name}")).is_ok();
                    if !packaged {
                        lock(&REFUSED).insert(copies.join(name.as_str()));
                    }
                    !packaged
                }
            })
            .collect()
    }

    /// Keeps the font `name` from the dev session, or reports why it is not one. [`settle`]
    /// follows the last one.
    pub fn receive(
        platform: &Platform,
        name: &PackedFont,
        contents: Result<impl Read, String>,
    ) -> bool {
        let dir = directory(platform);
        let one = copying(&dir.join(name.as_str()));
        let _copying = lock(&one);
        let kept = contents
            .and_then(|contents| store(contents, name, &dir).map_err(|error| error.to_string()));
        // Once a later save took its place, that one's fonts are what counts.
        if let Err(error) = &kept
            && host_names().contains(name)
        {
            crate::error!("theme font of host: {name}: {error}; the system's font is used");
        }
        kept.is_ok()
    }

    /// Drops what the product's theme named before, once all its fonts are here.
    pub fn settle(platform: &Platform) {
        sweep(&directory(platform), &host_names());
    }

    /// The fonts beside the theme a Runner starts with.
    pub fn take_all(platform: &Platform, from: &Path) {
        let dir = directory(platform);
        for name in host_names() {
            if dir.join(name.as_str()).is_file() {
                continue;
            }
            let file = fs::File::open(from.join(FONTS_DIR).join(name.as_str()));
            receive(platform, &name, file.map_err(|error| error.to_string()));
        }
        settle(platform);
    }
}

#[cfg(test)]
#[path = "theme_fonts_tests.rs"]
mod tests;
