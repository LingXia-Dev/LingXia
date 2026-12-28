//! Validate page headers with the decoder selected by the native SDK.
use crate::PageRenderer;
use crate::lxapp::config::LxAppPageEntry;
use lingxia_error::Error;
use std::io::{BufRead, Read};
use std::path::Path;
use std::sync::OnceLock;

type Reader = fn(&str) -> Result<String, String>;
static READER: OnceLock<Reader> = OnceLock::new();

pub fn register_view_reader(reader: Reader) {
    let _ = READER.set(reader);
}

pub(crate) fn check(
    renderer: PageRenderer,
    pages: &[LxAppPageEntry],
    logic: bool,
    mut read: impl FnMut(&str) -> Result<String, Error>,
) -> Result<(), Error> {
    if logic && !crate::js_appservice_supported() {
        return Err(crate::error::requires_runtime_upgrade(
            "host lacks Logic support",
        ));
    }
    if pages.is_empty() {
        return Ok(());
    }
    if renderer == PageRenderer::Webview {
        return if cfg!(feature = "webview") {
            Ok(())
        } else {
            Err(crate::error::requires_runtime_upgrade(
                "host lacks WebView support",
            ))
        };
    }
    // Standalone container users can supply their own page renderer.
    let Some(reader) = READER.get() else {
        return Ok(());
    };
    let mut contract = None;
    for page in pages {
        let header = read(&page.path)?;
        let wire = reader(&header)
            .map_err(|e| crate::error::app_incompatible(format!("{}: {e}", page.path)))?;
        if contract
            .replace(wire.clone())
            .is_some_and(|first| first != wire)
        {
            return Err(crate::error::app_incompatible(
                "mixed View contracts in one package",
            ));
        }
    }
    Ok(())
}

pub(crate) fn directory(
    root: &Path,
    renderer: PageRenderer,
    pages: &[LxAppPageEntry],
    logic: bool,
) -> Result<(), Error> {
    let mut modules = pages.to_vec();
    if renderer == PageRenderer::Gpu && READER.get().is_some() {
        collect_chunks(root, &root.join("_view"), &mut modules, 0)?;
    }
    check(renderer, &modules, logic, |path| {
        let file = std::fs::File::open(root.join(path))?;
        let mut header = String::new();
        std::io::BufReader::new(file.take(8192)).read_line(&mut header)?;
        Ok(header)
    })
}

// Shared runtime and language catalogue chunks have the same wire header.
fn collect_chunks(
    root: &Path,
    dir: &Path,
    modules: &mut Vec<LxAppPageEntry>,
    depth: u8,
) -> Result<(), Error> {
    if !dir.try_exists()? {
        return Ok(());
    }
    if dir.is_symlink() || depth > 1 {
        return Err(crate::error::app_incompatible(
            "invalid View chunk directory",
        ));
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect_chunks(root, &path, modules, depth + 1)?;
        } else if path.extension().is_some_and(|extension| extension == "js") {
            if !kind.is_file() {
                return Err(crate::error::app_incompatible("invalid View chunk file"));
            }
            let path = path
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .ok_or_else(|| crate::error::app_incompatible("invalid View chunk path"))?;
            modules.push(LxAppPageEntry {
                name: String::new(),
                path: path.to_owned(),
            });
        }
    }
    Ok(())
}
