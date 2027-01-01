//! `lingxia theme`: start, check and preview a theme.

mod build;
mod file;
#[cfg(test)]
mod font_tests;
mod fonts;
#[cfg(test)]
mod preference_tests;
pub(crate) mod preview;
#[cfg(test)]
#[path = "../../../crates/lingxia-view/tests/support/font.rs"]
pub(crate) mod test_font;
pub mod tokens;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use lingxia_theme::Pack;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{HOST_CONFIG_FILE, LingXiaConfig};
use build::Reading;
use file::Owner;
pub use fonts::{FontFile, added as fonts_added, place as place_fonts};

/// Where an lxapp keeps its own theme; without one the host's applies, else the default.
pub const THEME_PATH: &str = "theme.json";

/// Where a host keeps its themes: `themes/<id>.json`, the file name being the id.
pub const HOST_THEMES_DIR: &str = "themes";

/// Where the CLI keeps the schema of a theme file, from an lxapp or a host project; the file's
/// first line names it.
pub const SCHEMA_PATH: &str = ".lingxia/theme.schema.json";

/// Writes [`SCHEMA_PATH`] for the project at `root`: a host's themes, else an lxapp's.
pub fn write_schema(root: &Path) -> Result<()> {
    let text = if root.join(crate::config::HOST_CONFIG_FILE).is_file() {
        include_str!("../schemas/host-theme.schema.json")
    } else {
        include_str!("../schemas/lxapp-theme.schema.json")
    };
    crate::config::write_schema_file(root, SCHEMA_PATH, text)
}

#[derive(Subcommand, Debug)]
pub enum ThemeCommand {
    /// Start a theme file from one color
    New {
        /// The file to write: an lxapp's `theme.json`, or an app's `themes/<id>.json`
        file: Option<PathBuf>,
        /// The color of buttons, links and what is selected (#rrggbb)
        #[arg(long)]
        accent: Option<String>,
        /// Start from this theme file: it goes into `extends`
        #[arg(long)]
        extends: Option<PathBuf>,
    },
    /// Check that everything reads in light, dark and high contrast, as the build does
    Check {
        /// Defaults to the lxapp's effective theme, or all `themes/*.json` and local lxapp `theme.json` files from `resources.bundles` in a host project
        file: Option<PathBuf>,
    },
    /// Preview a live theme sample or save all four looks with `--shots DIR`
    #[command(
        after_help = "Press 1–4 to pick a look, Space or Enter to cycle, q to quit.\nUse `lingxia dev` to see your own pages."
    )]
    Preview {
        /// Theme file. Defaults to the app or lxapp theme here, a local theme.json, or LingXia's own
        file: Option<PathBuf>,
        /// Save light.png, dark.png, high-contrast-light.png and high-contrast-dark.png, then exit
        #[arg(long, value_name = "DIR")]
        shots: Option<PathBuf>,
    },
}

pub fn run(command: ThemeCommand) -> Result<()> {
    match command {
        ThemeCommand::New {
            file,
            accent,
            extends,
        } => {
            let file = match file {
                Some(file) => file,
                None if Path::new("lingxia.yaml").is_file()
                    && !is_lxapps(Path::new(THEME_PATH)) =>
                {
                    bail!(
                        "name the file: `lingxia theme new {HOST_THEMES_DIR}/<id>.json`; the app wears the one lingxia.yaml names, `theme: <id>`"
                    )
                }
                None => PathBuf::from(THEME_PATH),
            };
            new(&file, accent.as_deref(), extends.as_deref())
        }
        ThemeCommand::Check { file } => check(Path::new("."), file),
        ThemeCommand::Preview { file, shots } => preview::run(file, shots),
    }
}

fn bundled_lxapps<'a>(
    root: &'a Path,
    config: &'a LingXiaConfig,
) -> impl Iterator<Item = PathBuf> + 'a {
    let mut seen = std::collections::HashSet::new();
    config
        .resources
        .iter()
        .flat_map(|resources| resources.lxapp_bundles())
        .filter_map(|bundle| bundle.path.as_ref())
        .map(move |path| root.join(path))
        .filter(|path| path.join(THEME_PATH).is_file())
        .filter(move |path| seen.insert(dunce::canonicalize(path).unwrap_or_else(|_| path.clone())))
        .filter(|path| !crate::lxapp::is_built_bundle_dir(path))
}

pub(crate) fn shown_host(host: &Path) -> String {
    let shown = file::shown(host);
    if Path::new(&shown).is_absolute()
        && let Ok(relative) = path_from(Path::new("."), host)
        && relative.len() < shown.len()
    {
        return relative;
    }
    shown
}

pub(crate) fn replacement_note(lxapp: &Path, host: &Path) -> Option<String> {
    let own = lxapp.join(THEME_PATH);
    if !own.is_file() || !host.is_file() || crate::lxapp::is_built_bundle_dir(lxapp) {
        return None;
    }
    if dunce::canonicalize(&own).ok() == dunce::canonicalize(host).ok() {
        return None;
    }
    Some(format!(
        "note: {} replaces {} on this lxapp's pages; delete it to follow the app",
        file::shown(&own),
        shown_host(host)
    ))
}

pub(crate) fn replacement_notes(
    root: &Path,
    config: &LingXiaConfig,
    session: Option<&Path>,
) -> Vec<String> {
    let host = session.map(Path::to_owned).or_else(|| {
        let id = config.theme.as_ref().and_then(|theme| theme.id());
        select_host(&host_files(root), id).ok().flatten().cloned()
    });
    let Some(host) = host else { return Vec::new() };
    bundled_lxapps(root, config)
        .filter_map(|path| replacement_note(&path, &host))
        .collect()
}

fn check(root: &Path, file: Option<PathBuf>) -> Result<()> {
    let files = match file {
        Some(file) if !file.is_file() => bail!("{}", missing(&file)),
        Some(file) => vec![file],
        None if root.join(HOST_CONFIG_FILE).is_file() => {
            let config = LingXiaConfig::load(root)?;
            let mut files = host_files(root);
            for line in replacement_notes(root, &config, None) {
                println!("{line}");
            }
            files.extend(bundled_lxapps(root, &config).map(|path| path.join(THEME_PATH)));
            if files.is_empty() {
                select_host(&files, config.theme.as_ref().and_then(|theme| theme.id()))?;
            }
            files
        }
        None if root.join("lxapp.json").is_file() => {
            let own = root.join(THEME_PATH);
            let host = crate::commands::dev::runner_theme(root);
            if own.is_file() {
                if let Ok(Some((host, _))) = host
                    && let Some(line) = replacement_note(root, &host)
                {
                    println!("{line}");
                }
                vec![own]
            } else {
                host?.map(|(file, _)| file).into_iter().collect()
            }
        }
        None if root.join(THEME_PATH).is_file() => vec![root.join(THEME_PATH)],
        None => {
            let files = host_files(root);
            if files.is_empty() {
                bail!("no theme here: name a theme file or run `lingxia theme check` in a project");
            }
            files
        }
    };
    if files.is_empty() {
        println!("Using the default theme.");
        return Ok(());
    }
    let mut faults = Vec::new();
    for file in &files {
        let owner = owner_of(file);
        if let Some(fault) = refused_id(file).filter(|_| is_hosts(file)) {
            faults.push(fault);
            continue;
        }
        let reading = read(file, owner);
        let found = reading.faults();
        if !found.is_empty() {
            faults.extend(found);
            continue;
        }
        // Nobody writes high contrast, so what misses there is LingXia's to mend and stops no one.
        let strong: Vec<_> = reading
            .pack
            .iter()
            .flat_map(lingxia_theme::check_high_contrast)
            .collect();
        let looks = if strong.is_empty() {
            "light, dark and high contrast"
        } else {
            "light and dark"
        };
        println!("{}: everything reads in {looks}", file::shown(file));
        for line in build::fates(&reading, owner) {
            println!("  {line}");
        }
        for line in reading.pack.iter().flat_map(build::own_pairs) {
            println!("  {line}");
        }
        for line in reading.notes(owner) {
            println!("  note: {line}");
        }
        for problem in strong {
            println!(
                "  note: {}",
                build::missed_by_lingxia(&reading.theme, &problem)
            );
        }
        advise(&reading, owner);
    }
    if !faults.is_empty() {
        faults.dedup();
        bail!("{}", faults.join("\n"));
    }
    Ok(())
}

/// Why there is nothing to check at `path`, with the theme it may have been meant for.
fn missing(path: &Path) -> String {
    let shown = file::shown(path);
    if path.is_dir() {
        return format!("{shown} is a folder; name a theme file in it");
    }
    let id = path.file_name().unwrap_or_default().to_string_lossy();
    let id = id.strip_suffix(".json").unwrap_or(&id);
    let known = Path::new(HOST_THEMES_DIR).join(format!("{id}.json"));
    if known.is_file() {
        format!(
            "there is no file {shown}; did you mean {}?",
            file::shown(&known)
        )
    } else {
        format!("there is no file {shown}; `lingxia theme new` writes one")
    }
}

/// Whether `path` is a theme a host may choose: a file directly in the `themes/` beside its
/// `lingxia.yaml`.
fn is_hosts(path: &Path) -> bool {
    let dir = path.parent().unwrap_or(Path::new(""));
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let Ok(dir) = std::path::absolute(dir) else {
        return false;
    };
    dir.file_name().is_some_and(|name| name == HOST_THEMES_DIR)
        && dir
            .with_file_name(crate::config::HOST_CONFIG_FILE)
            .is_file()
}

/// Whether the name of the file at `path` can be a theme's id.
fn is_id(path: &Path) -> bool {
    path.file_stem()
        .is_some_and(|stem| lingxia_theme::is_kebab(&stem.to_string_lossy()))
}

/// What is wrong with the name of a host's theme file.
fn refused_id(path: &Path) -> Option<String> {
    if is_id(path) {
        return None;
    }
    Some(format!(
        "{}: the name of the file is the theme's id: lowercase words with dashes, such as {HOST_THEMES_DIR}/ocean.json",
        file::shown(path)
    ))
}

/// Whether the theme file at `path` is an lxapp's own, beside its manifest.
fn is_lxapps(path: &Path) -> bool {
    MANIFESTS
        .iter()
        .any(|manifest| path.with_file_name(manifest).is_file())
}

const MANIFESTS: [&str; 2] = ["lxapp.json", "lxplugin.json"];

fn owner_of(path: &Path) -> Owner {
    if is_lxapps(path) {
        Owner::Lxapp
    } else {
        Owner::Host
    }
}

/// What a device's log calls the theme at `path`: a host's by its id, an lxapp's by its `appId`.
fn name_of(path: &Path, owner: Owner) -> String {
    let stem = || {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
    };
    let app_id = || {
        MANIFESTS.iter().find_map(|manifest| {
            let text = fs::read_to_string(path.with_file_name(manifest)).ok()?;
            let manifest: Value = serde_json::from_str(&text).ok()?;
            Some(manifest.get("appId")?.as_str()?.to_owned())
        })
    };
    let name = match owner {
        Owner::Lxapp => app_id().or_else(stem),
        Owner::Host => stem(),
    };
    name.unwrap_or_default()
}

fn read(path: &Path, owner: Owner) -> Reading {
    build::read(path, owner, &name_of(path, owner))
}

/// The languages of the app a theme at `path` is for.
fn languages(path: &Path, owner: Owner) -> Vec<String> {
    let dir = path.parent().unwrap_or(Path::new(""));
    if owner == Owner::Lxapp {
        return crate::lxapp::declared_languages(dir);
    }
    if !is_hosts(path) {
        return Vec::new();
    }
    crate::config::LingXiaConfig::load(&dir.join(".."))
        .ok()
        .and_then(|config| config.app)
        .map(|app| app.product_languages())
        .unwrap_or_default()
}

/// What is wrong with a `font` in the theme of an lxapp that hosts without it are to open: they
/// cannot read the theme.
fn too_early(theme: &file::Theme, path: &Path, owner: Owner) -> Option<file::Fault> {
    let face = theme.font.iter().flatten().next()?;
    if owner != Owner::Lxapp {
        return None;
    }
    let (name, manifest) = MANIFESTS.iter().find_map(|name| {
        let text = fs::read_to_string(path.with_file_name(name)).ok()?;
        Some((*name, serde_json::from_str::<Value>(&text).ok()?))
    })?;
    let floor = crate::versions::min_runtime_floor();
    let least = match manifest.get("minRuntime").and_then(Value::as_str) {
        Some(least) => least,
        // A build writes its own line into a plugin that says none.
        None if name == "lxplugin.json" => floor.as_str(),
        None => return None,
    };
    if crate::versions::carries_theme_fonts(least) {
        return None;
    }
    let needed = crate::versions::THEME_FONTS_RUNTIME;
    let text = if crate::versions::carries_theme_fonts(&floor) {
        format!(
            "font needs \"minRuntime\": \"{needed}\" or later in {name}, which says {least}: an earlier host cannot read this theme"
        )
    } else {
        format!(
            "this CLI builds for hosts up to {floor}, which cannot read font; build with the CLI of {needed} or later, or leave font out"
        )
    };
    Some(file::Fault {
        at: face.at[0],
        text,
    })
}

/// The theme of a host at `path`, completed; or the default one. Fails with every problem of the
/// file, each at its line.
pub fn load(path: Option<&Path>) -> Result<Pack> {
    load_as(path, Owner::Host)
}

/// [`load`] for an lxapp's own theme, which has no `shell`.
pub fn load_lxapp(path: Option<&Path>) -> Result<Pack> {
    load_as(path, Owner::Lxapp)
}

/// [`load_lxapp`] with the font files that ship beside it.
pub fn load_lxapp_whole(path: &Path) -> Result<LoadedTheme> {
    checked(path, Owner::Lxapp)
}

fn load_as(path: Option<&Path>, owner: Owner) -> Result<Pack> {
    let Some(path) = path else {
        return Ok(lingxia_theme::default_pack());
    };
    Ok(checked(path, owner)?.pack)
}

#[derive(Debug, serde::Serialize)]
pub struct LoadedTheme {
    pub pack: Pack,
    pub written: file::Theme,
    /// What `pack` names, to be put beside it with [`place_fonts`].
    #[serde(skip)]
    pub fonts: Vec<FontFile>,
}

impl std::ops::Deref for LoadedTheme {
    type Target = Pack;
    fn deref(&self) -> &Pack {
        &self.pack
    }
}

pub fn load_host(path: &Path) -> Result<LoadedTheme> {
    checked(path, Owner::Host)
}

fn checked(path: &Path, owner: Owner) -> Result<LoadedTheme> {
    let reading = read(path, owner);
    let faults = reading.faults();
    if !faults.is_empty() {
        bail!("{}", faults.join("\n"));
    }
    advise(&reading, owner);
    let pack = reading
        .pack
        .with_context(|| format!("{} cannot be read", path.display()))?;
    Ok(LoadedTheme {
        pack,
        written: reading.theme,
        fonts: reading.fonts.files,
    })
}

/// Prints what is right but may not be meant, of what the author wrote. One build loads the theme
/// for its tokens and again for its pages; each line is said once.
fn advise(reading: &Reading, owner: Owner) {
    static ADVISED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut advised = ADVISED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let warnings = reading.warnings(owner).into_iter();
    let lines = warnings.map(|warning| format!("warning: {warning}"));
    for line in lines.chain(reading.chain.notes.iter().cloned()) {
        if !advised.contains(&line) {
            eprintln!("{line}");
            advised.push(line);
        }
    }
}

/// The files the theme at `path` is made of: its own, each it starts from and their fonts, one
/// that is missing included.
pub(crate) fn files(path: &Path) -> Vec<PathBuf> {
    let mut chain = file::chain(path, Owner::Host);
    chain.paths.append(&mut chain.fonts);
    chain.paths
}

/// Every theme of the host at `root`.
pub(crate) fn host_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = match fs::read_dir(root.join(HOST_THEMES_DIR)) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect(),
        Err(_) => Vec::new(),
    };
    files.sort();
    files
}

/// The host's theme, completed: `id` names one of `themes/<id>.json`; without one, the only file
/// there. Every file there is checked, so a broken theme fails the build even when unused.
pub fn host_theme(root: &Path, id: Option<&str>) -> Result<Option<LoadedTheme>> {
    Ok(host_theme_with_file(root, id)?.map(|(_, theme)| theme))
}

pub(crate) fn host_theme_with_file(
    root: &Path,
    id: Option<&str>,
) -> Result<Option<(PathBuf, LoadedTheme)>> {
    let files = host_files(root);
    let selected = select_host(&files, id);
    let mut theme = None;
    let mut faults: Vec<String> = Vec::new();
    for file in &files {
        if let Some(fault) = refused_id(file) {
            faults.push(fault);
            continue;
        }
        match load_host(file) {
            Ok(pack) if matches!(&selected, Ok(Some(path)) if *path == file) => {
                theme = Some((file.clone(), pack));
            }
            Ok(_) => {}
            Err(error) => faults.push(error.to_string()),
        }
    }
    if !faults.is_empty() {
        bail!("{}", faults.join("\n"));
    }
    selected.map(|_| theme)
}

fn select_host<'a>(themes: &'a [PathBuf], id: Option<&str>) -> Result<Option<&'a PathBuf>> {
    let ids = themes
        .iter()
        .map(|file| name_of(file, Owner::Host))
        .collect::<Vec<_>>()
        .join(", ");
    match id {
        Some(id) => themes
            .iter()
            .find(|file| name_of(file, Owner::Host) == id)
            .map(Some)
            .with_context(|| match ids.is_empty() {
                true => format!(
                    "lingxia.yaml names theme {id}, but there is no {HOST_THEMES_DIR}/{id}.json"
                ),
                false => {
                    format!("lingxia.yaml names theme {id}, but {HOST_THEMES_DIR}/ holds {ids}")
                }
            }),
        None if themes.len() > 1 => bail!(
            "{HOST_THEMES_DIR}/ holds {ids}; name the product's theme with `theme: <id>` in lingxia.yaml"
        ),
        None => Ok(themes.first()),
    }
}

/// The lxapp theme at `root` in its four looks, for the page compiler; the one last shipped to
/// `output` while the file does not pass, so that pages keep the classes of its own colors.
pub fn project_looks(root: &Path, output: &Path) -> Value {
    let theme = root.join(THEME_PATH);
    if !theme.is_file() {
        return Value::Null;
    }
    load_lxapp(Some(&theme))
        .ok()
        .or_else(|| serde_json::from_str(&fs::read_to_string(output.join(THEME_PATH)).ok()?).ok())
        .map_or(Value::Null, |pack| looks(&pack))
}

/// `pack` resolved for light, dark and both high-contrast looks: each role and `app.<name>`.
pub fn looks(pack: &Pack) -> Value {
    use lingxia_theme::Appearance::{Dark, Light};
    let mut looks = serde_json::Map::new();
    for (look, appearance, high_contrast) in [
        ("light", Light, false),
        ("dark", Dark, false),
        ("high-contrast-light", Light, true),
        ("high-contrast-dark", Dark, true),
    ] {
        let prefs = lingxia_theme::Prefs {
            appearance,
            high_contrast,
            ..Default::default()
        };
        let Ok(theme) = lingxia_theme::resolve(pack, &prefs) else {
            continue;
        };
        let mut colors: serde_json::Map<String, Value> = lingxia_theme::Role::ALL
            .into_iter()
            .map(|role| (role.name().to_owned(), theme.color(role).hex().into()))
            .collect();
        for (name, color) in &theme.app {
            colors.insert(format!("app.{name}"), color.hex().into());
        }
        looks.insert(look.to_owned(), colors.into());
    }
    looks.into()
}

/// The project a theme file in `dir` belongs to, an lxapp's own folder or the host's above it, and
/// how the file names that project's schema.
fn schema_from(dir: &Path) -> Option<(PathBuf, String)> {
    let has = |root: &Path, files: &[&str]| files.iter().any(|file| root.join(file).is_file());
    let host = [crate::config::HOST_CONFIG_FILE];
    if has(dir, &MANIFESTS) || has(dir, &host) {
        return Some((dir.to_path_buf(), format!("./{SCHEMA_PATH}")));
    }
    let dir = dunce::canonicalize(dir).ok()?;
    let (up, project) = dir
        .ancestors()
        .enumerate()
        .find(|(_, above)| has(above, &host))?;
    // Only a host's `themes/` holds its themes; a file elsewhere below it is no theme of its own.
    dir.starts_with(project.join(HOST_THEMES_DIR)).then(|| {
        (
            project.to_path_buf(),
            format!("{}{SCHEMA_PATH}", "../".repeat(up)),
        )
    })
}

/// `path` as a file in `dir` names it: `./brand.json`, `../shared/brand.json`.
fn path_from(dir: &Path, path: &Path) -> Result<String> {
    let real = |path: &Path| {
        dunce::canonicalize(path).with_context(|| format!("no such file: {}", path.display()))
    };
    let (dir, path) = (real(dir)?, real(path)?);
    let shared = dir
        .components()
        .zip(path.components())
        .take_while(|(a, b)| a == b)
        .count();
    if shared == 0 {
        bail!("{} is not on the disk of the new file", path.display());
    }
    let up = dir.components().count() - shared;
    let mut parts = vec![if up == 0 { "." } else { ".." }.to_owned()];
    parts.extend((1..up).map(|_| "..".to_owned()));
    parts.extend(
        path.components()
            .skip(shared)
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    Ok(parts.join("/"))
}

/// What to write instead of `out`, when a host would not find its theme there.
fn elsewhere(out: &Path, root: &Path) -> Option<String> {
    let host = root.join(crate::config::HOST_CONFIG_FILE).is_file();
    if !host || is_lxapps(out) {
        return None;
    }
    let themes = Path::new(HOST_THEMES_DIR);
    let inside = root.join(themes);
    let out = &PathBuf::from(file::shown(out));
    let named = out.extension().is_some_and(|end| end == "json") && is_id(out);
    if named && (out.starts_with(themes) || out.starts_with(&inside)) {
        return None;
    }
    let id = out
        .file_stem()
        .and_then(|stem| file::kebab(&stem.to_string_lossy()))
        .unwrap_or("ocean".to_owned());
    let folder = out
        .parent()
        .and_then(|dir| {
            dir.strip_prefix(&inside)
                .ok()
                .or(dir.strip_prefix(themes).ok())
        })
        .unwrap_or(Path::new(""));
    let path = themes.join(folder).join(format!("{id}.json"));
    Some(path.display().to_string().replace('\\', "/"))
}

fn new(out: &Path, accent: Option<&str>, extends: Option<&Path>) -> Result<()> {
    let shown = file::shown(out);
    if let Some(path) = elsewhere(out, Path::new("")) {
        bail!("an app finds its themes in {HOST_THEMES_DIR}/; write `lingxia theme new {path}`");
    }
    if out.exists() {
        bail!("{shown} exists; a new theme does not replace it");
    }
    let accent = match accent {
        Some(accent) => Some(
            lingxia_theme::Rgba::parse(accent)
                .with_context(|| format!("--accent {accent} is not a color such as \"#2563eb\""))?,
        ),
        None if extends.is_none() => lingxia_theme::default_pack()
            .accent
            .map(|accent| accent.seed),
        None => None,
    };
    let dir = out
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut lines = Vec::new();
    if let Some((project, schema)) = schema_from(dir) {
        write_schema(&project)?;
        lines.push(format!(r#"  "$schema": "{schema}""#));
    }
    if let Some(base) = extends {
        lines.push(format!(
            r#"  "extends": {}"#,
            serde_json::json!(path_from(dir, base)?)
        ));
    }
    if let Some(accent) = accent {
        lines.push(format!(r#"  "accent": "{}""#, accent.hex()));
    }
    fs::write(out, format!("{{\n{}\n}}\n", lines.join(",\n")))
        .with_context(|| format!("write {}", out.display()))?;
    // A theme that does not pass is not left behind.
    if let Err(error) = load_as(Some(out), owner_of(out)) {
        fs::remove_file(out)?;
        return Err(error);
    }
    println!("Wrote {shown}; `lingxia theme check` says what LingXia makes of it");
    Ok(())
}

#[cfg(test)]
mod tests;
