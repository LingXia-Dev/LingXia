//! Validate page headers with the decoder selected by the native SDK.
use crate::PageRenderer;
use crate::lxapp::config::LxAppPageEntry;
use lingxia_error::Error;
use lingxia_platform::{Platform, traits::prelude::*};
use std::io::{BufRead, Read};
use std::path::Path;
use std::sync::OnceLock;

type Reader = fn(&str) -> Result<String, String>;
static READER: OnceLock<Reader> = OnceLock::new();

pub fn register_view_reader(reader: Reader) {
    let _ = READER.set(reader);
}

pub(crate) fn capability_key() -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{:?}",
        crate::SDK_RUNTIME_VERSION,
        lingxia_host_config::product_version().unwrap_or_default(),
        crate::js_appservice_supported(),
        cfg!(feature = "webview"),
        READER.get().is_some(),
        crate::lxapp::host_class::host_class().as_str(),
        crate::host::linked_versions()
    )
}

fn check(
    reader: Option<Reader>,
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
    let Some(reader) = reader else {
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
    check(READER.get().copied(), renderer, &modules, logic, |path| {
        header(std::fs::File::open(root.join(path))?)
    })
}

fn header(reader: impl Read) -> Result<String, Error> {
    let mut header = String::new();
    std::io::BufReader::new(reader.take(8192)).read_line(&mut header)?;
    Ok(header)
}

pub(crate) fn assets(
    runtime: &Platform,
    appid: &str,
    renderer: PageRenderer,
    pages: &[LxAppPageEntry],
    logic: bool,
) -> Result<(), Error> {
    check_assets(
        runtime,
        appid,
        renderer,
        pages,
        logic,
        READER.get().copied(),
    )
}

fn check_assets(
    runtime: &Platform,
    appid: &str,
    renderer: PageRenderer,
    pages: &[LxAppPageEntry],
    logic: bool,
    reader: Option<Reader>,
) -> Result<(), Error> {
    let mut modules = pages.to_vec();
    let prefix = format!("{appid}/");
    if renderer == PageRenderer::Gpu && reader.is_some() {
        for entry in runtime.asset_dir_iter(appid) {
            let entry = entry?;
            let path = entry.path.strip_prefix(&prefix).unwrap_or(&entry.path);
            if path.starts_with("_view/") && path.ends_with(".js") {
                if path.split('/').count() > 3 {
                    return Err(crate::error::app_incompatible(
                        "invalid View chunk directory",
                    ));
                }
                modules.push(LxAppPageEntry {
                    name: String::new(),
                    path: path.to_owned(),
                });
            }
        }
    }
    check(reader, renderer, &modules, logic, |path| {
        header(runtime.read_asset(&format!("{prefix}{path}"))?)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalogues_must_match_the_page_even_without_ota() {
        let tmp = tempfile::tempdir().unwrap();
        let runtime = Platform::new(
            tmp.path().join("data").display().to_string(),
            tmp.path().join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap();
        let pages = [LxAppPageEntry {
            name: "home".into(),
            path: "home.js".into(),
        }];
        runtime.put_asset("shop/home.js", b"old\npage".to_vec());
        runtime.put_asset("shop/_view/shared.js", b"old\nshared".to_vec());
        let verify = || {
            check_assets(
                &runtime,
                "shop",
                PageRenderer::Gpu,
                &pages,
                false,
                Some(|header| Ok(header.trim().to_owned())),
            )
        };
        runtime.put_asset("shop/_view/shared/en.js", b"old\nen".to_vec());
        verify().unwrap();
        runtime.put_asset("shop/_view/shared/en.js", b"new\nen".to_vec());
        assert!(verify().is_err());
    }
}
