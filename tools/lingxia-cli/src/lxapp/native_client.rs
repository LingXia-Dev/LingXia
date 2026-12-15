//! The typed native clients in `.lingxia/`, generated from the Rust routes this lxapp calls.
//!
//! A host project's lxapp calls the crate `lingxia.yaml` names; an lxapp inside a Cargo package
//! calls that package's routes. Either way the client also carries every library crate in that
//! crate's dependency graph that declares `lingxia::routes!()`, found from its lock file
//! for every platform `lingxia.yaml` enables. A route crate `lingxia` itself installs serves only
//! the system lxapp that names it, and a client leaves out routes the lxapp's class may not call.

use crate::config::{HOST_CONFIG_FILE, LingXiaConfig};
use crate::host_assets::SYSTEM_LXAPPS;
use crate::lxapp::framework::{ProjectFramework, is_gpu_lxapp};
use crate::lxapp::project::Project;
use anyhow::{Context, Result, bail};
use colored::Colorize;
use lingxia_native_codegen::{CallerClass, ViewClient};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The crates whose routes one lxapp's client carries.
#[derive(Debug)]
pub(crate) struct RouteSources {
    /// The lxapp's own crate's `src/` first, then each library route crate's.
    pub(crate) crates: Vec<RouteCrate>,
    /// Library route crates the host's `host!` does not list: the host installs none of their
    /// routes, so the client leaves them out.
    pub(crate) unlisted: Vec<String>,
    /// Native extensions the host crate reaches only through another crate. Cargo hands an
    /// extension to its direct dependents only, so the host links none of them.
    pub(crate) indirect: Vec<(String, String)>,
    /// Per platform, the native extensions the host crate links: id to version.
    pub(crate) linked: Vec<(String, BTreeMap<String, String>)>,
    /// The platforms whose dependency graph could not be resolved, and why.
    pub(crate) skipped: Vec<String>,
    pub(crate) caller: CallerClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RouteCrate {
    pub(crate) src: PathBuf,
    /// Source a developer edits, not a registry or git checkout.
    pub(crate) local: bool,
}

pub fn generate(project: &Project) -> Result<()> {
    let out = project.root.join(".lingxia");
    let view = view_client(project);
    let Some(sources) = route_sources(&project.root)? else {
        if let Some(file) = native_caller(&project.root)? {
            bail!(
                "{} calls natives, but no Rust crate serves this lxapp: bundle it from a host \
                 project's `lingxia.yaml`, or keep it inside the crate that defines its routes",
                file.display()
            );
        }
        return clear(&out);
    };
    // A dev session regenerates often; a platform that stays unresolvable is reported once.
    static REPORTED: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
    for reason in &sources.skipped {
        let mut reported = REPORTED.lock().unwrap_or_else(|poison| poison.into_inner());
        if reported.insert(reason.clone()) {
            eprintln!(
                "{} the native client may miss route crates: {reason}",
                "warning:".yellow()
            );
        }
    }
    check_native_extensions(&project.root, &sources)?;
    for (name, via) in &sources.indirect {
        eprintln!(
            "{} {name} is a native extension {via} depends on, but the host crate does not depend on it directly, so it is not linked; add it to the host crate's [dependencies]",
            "warning:".yellow()
        );
    }
    for name in &sources.unlisted {
        eprintln!(
            "{} {name} has routes but host! does not list it; add it to `lingxia::host!(…, routes = [..])`",
            "warning:".yellow()
        );
    }
    let srcs: Vec<PathBuf> = sources.crates.iter().map(|c| c.src.clone()).collect();
    let warnings = lingxia_native_codegen::generate_clients(&srcs, &out, view, sources.caller)
        .with_context(|| format!("native client from {}", srcs[0].display()))?;
    for warning in warnings {
        eprintln!("{} {warning}", "warning:".yellow());
    }
    Ok(())
}

/// Refuses an lxapp whose `nativeExtensions` the host crate does not link on some platform:
/// the runtime would refuse the package at install.
fn check_native_extensions(lxapp_root: &Path, sources: &RouteSources) -> Result<()> {
    let Ok(text) = fs::read_to_string(lxapp_root.join("lxapp.json")) else {
        return Ok(());
    };
    let manifest: serde_json::Value = serde_json::from_str(&text).context("parse lxapp.json")?;
    let empty = serde_json::Map::new();
    let required = match &manifest["nativeExtensions"] {
        serde_json::Value::Object(required) => required,
        _ => &empty,
    };
    let mut wanted = Vec::new();
    for (id, entry) in required {
        let need = lingxia_native_codegen::extension::requirement_entry(id, entry)
            .map_err(|err| anyhow::anyhow!("lxapp.json nativeExtensions: {err}"))?;
        wanted.push((id, need));
    }
    undeclared_extension(lxapp_root, &wanted, sources)?;
    for (platform, linked) in &sources.linked {
        for (id, need) in &wanted {
            if !need.binds(platform) {
                continue;
            }
            if let Some(unmet) = unmet_extension(id, need.line, linked.get(*id).map(String::as_str))
            {
                bail!("lxapp.json {unmet} on {platform}");
            }
        }
    }
    Ok(())
}

/// Refuses an lxapp that calls a linked extension its `nativeExtensions` leaves out: a package
/// downloaded by a host without it would install, and its calls fail `E_NOT_FOUND`.
fn undeclared_extension(
    lxapp_root: &Path,
    wanted: &[(&String, lingxia_native_codegen::extension::Requirement)],
    sources: &RouteSources,
) -> Result<()> {
    let mut linked: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for (platform, extensions) in &sources.linked {
        for (id, version) in extensions {
            linked.entry(id).or_default().push((platform, version));
        }
    }
    for (id, on) in linked {
        if wanted.iter().any(|(wanted, _)| wanted.as_str() == id) {
            continue;
        }
        // An extension's routes are under its id's last label.
        let ns = id.rsplit('.').next().unwrap_or(id);
        // Mocks never ship.
        let Some(file) = find_source(lxapp_root, &["mocks"], |text| calls_namespace(text, ns))?
        else {
            continue;
        };
        let file = file.strip_prefix(lxapp_root).unwrap_or(&file).display();
        let access = if ns.contains('-') {
            format!("native[\"{ns}\"]")
        } else {
            format!("native.{ns}")
        };
        bail!(
            "{file} calls `{access}`, native extension {id}, which lxapp.json does not \
             require: a host without it would install this lxapp and fail its calls. Add to \
             lxapp.json:\n  {}",
            suggested_need(id, &on, &sources.linked)
        );
    }
    Ok(())
}

/// The `nativeExtensions` entry for `id` as the host links it: the oldest linked `major.minor`,
/// with `on` naming the host classes whose every platform links it when not all do.
fn suggested_need(
    id: &str,
    on: &[(&str, &str)],
    linked: &[(String, BTreeMap<String, String>)],
) -> String {
    use lingxia_native_codegen::extension::host_class;
    let line = on
        .iter()
        .filter_map(|(_, version)| {
            let mut parts = version.split('.').map(str::parse::<u32>);
            Some((parts.next()?.ok()?, parts.next()?.ok()?))
        })
        .min()
        .unwrap_or((0, 0));
    let version = format!("{}.{}", line.0, line.1);
    let platforms: Vec<&str> = linked.iter().map(|(p, _)| p.as_str()).collect();
    if platforms.iter().all(|p| on.iter().any(|(q, _)| q == p)) {
        return format!(r#""nativeExtensions": {{ "{id}": "{version}" }}"#);
    }
    let classes: Vec<String> = ["mobile", "desktop"]
        .into_iter()
        .filter(|class| {
            let members: Vec<&&str> = platforms
                .iter()
                .filter(|p| host_class(p) == Some(*class))
                .collect();
            !members.is_empty() && members.iter().all(|p| on.iter().any(|(q, _)| q == *p))
        })
        .map(|class| format!("\"{class}\""))
        .collect();
    if classes.is_empty() {
        // No class links it throughout; the per-platform check then names where it is missing.
        return format!(r#""nativeExtensions": {{ "{id}": "{version}" }}"#);
    }
    format!(
        r#""nativeExtensions": {{ "{id}": {{ "version": "{version}", "on": [{}] }} }}"#,
        classes.join(", ")
    )
}

/// Why `linked` does not meet `major.minor` on extension `id`, as the runtime decides.
fn unmet_extension(id: &str, (major, minor): (u32, u32), linked: Option<&str>) -> Option<String> {
    let Some(linked) = linked else {
        return Some(format!(
            "needs native extension {id} {major}.{minor}, and the host crate does not depend on it; add it to the host crate's [dependencies]"
        ));
    };
    (!lingxia_native_codegen::extension::meets(linked, (major, minor))).then(|| {
        format!("needs native extension {id} {major}.{minor}, and the host crate links {linked}")
    })
}

/// The WebView client the pages import; a GPU View reaches natives only through its Logic.
fn view_client(project: &Project) -> Option<ViewClient> {
    if is_gpu_lxapp(&project.root) {
        return None;
    }
    Some(match project.framework {
        ProjectFramework::Html => ViewClient::BrowserGlobal,
        ProjectFramework::React => ViewClient::TypeScript,
    })
}

fn clear(out: &Path) -> Result<()> {
    for name in [
        lingxia_native_codegen::LOGIC_CLIENT,
        ViewClient::TypeScript.file_name(),
        ViewClient::BrowserGlobal.file_name(),
    ] {
        match fs::remove_file(out.join(name)) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                return Err(err).with_context(|| format!("remove {}", out.join(name).display()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// The crates whose routes `lxapp_root` calls: the nearest `lingxia.yaml`'s crate, when it
/// bundles this lxapp, or the nearest package; a workspace-only manifest means none.
pub(crate) fn route_sources(lxapp_root: &Path) -> Result<Option<RouteSources>> {
    let lxapp_root = fs::canonicalize(lxapp_root)
        .with_context(|| format!("resolve {}", lxapp_root.display()))?;
    let mut own = None;
    for dir in lxapp_root.ancestors() {
        if dir.join(HOST_CONFIG_FILE).is_file() {
            own = host_route_source(dir, &lxapp_root)?;
            break;
        }
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file() {
            let text = fs::read_to_string(&manifest)
                .with_context(|| format!("read {}", manifest.display()))?;
            let is_package = text.lines().any(|line| line.trim() == "[package]");
            own = is_package
                .then(|| dir.join("src"))
                .filter(|src| src.is_dir())
                .map(|src| HostCrate {
                    src,
                    platforms: Vec::new(),
                    framework_routes: None,
                    caller: package_caller(&lxapp_root),
                });
            break;
        }
    }
    let Some(HostCrate {
        src,
        platforms,
        framework_routes,
        caller,
    }) = own
    else {
        return Ok(None);
    };
    let mut sources = RouteSources {
        crates: vec![RouteCrate {
            src: src.clone(),
            local: true,
        }],
        unlisted: Vec::new(),
        indirect: Vec::new(),
        linked: Vec::new(),
        skipped: Vec::new(),
        caller,
    };
    let crate_dir = src.parent().unwrap_or(&src);
    // A package outside a host project has no platforms of its own: this machine's stands in.
    let targets: Vec<(String, &str, Vec<String>)> = if platforms.is_empty() {
        vec![("this machine".to_string(), "host-tuple", Vec::new())]
    } else {
        platforms
            .into_iter()
            .filter_map(|(platform, features)| {
                platform_target(&platform).map(|target| (platform, target, features))
            })
            .collect()
    };
    let resolved: Vec<(String, Result<Vec<LibraryRoutes>>)> = std::thread::scope(|scope| {
        let runs: Vec<_> = targets
            .iter()
            .map(|(platform, target, features)| {
                let run = scope.spawn(move || library_route_crates(crate_dir, target, features));
                (platform.clone(), run)
            })
            .collect();
        runs.into_iter()
            .map(|(platform, run)| {
                let result = run
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("cargo metadata panicked")));
                (platform, result)
            })
            .collect()
    });
    let mut libraries: Vec<LibraryRoutes> = Vec::new();
    for (platform, result) in resolved {
        match result {
            Ok(found) => {
                let linked = found
                    .iter()
                    .filter(|library| library.direct)
                    .filter_map(|library| library.extension.clone())
                    .collect();
                sources.linked.push((platform, linked));
                for library in found {
                    if !libraries
                        .iter()
                        .any(|known| known.package == library.package)
                    {
                        libraries.push(library);
                    }
                }
            }
            Err(err) => sources.skipped.push(format!("{platform}: {err:#}")),
        }
    }
    libraries.sort_by(|a, b| a.package.cmp(&b.package));
    let listed = lingxia_native_codegen::host_route_crates(&src.join("lib.rs"))
        .ok()
        .flatten();
    for library in libraries {
        if library.framework && framework_routes != Some(library.package.as_str()) {
            continue;
        }
        // The host's build script links an extension it depends on; nothing lists it.
        if library.extension.is_some() {
            if library.direct {
                sources.crates.push(library.source);
            } else {
                let via = library.via.unwrap_or_default();
                sources.indirect.push((library.package, via));
            }
            continue;
        }
        if let Some(listed) = &listed
            && !library.framework
            && !listed.contains(&library.lib_name)
        {
            sources.unlisted.push(library.package);
            continue;
        }
        sources.crates.push(library.source);
    }
    Ok(Some(sources))
}

/// The target a platform's host library is built for. Only its OS decides which crates resolve.
fn platform_target(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "android" => "aarch64-linux-android",
        "ios" => "aarch64-apple-ios",
        "macos" => "aarch64-apple-darwin",
        "harmony" => "aarch64-unknown-linux-ohos",
        "windows" => "x86_64-pc-windows-msvc",
        _ => return None,
    })
}

/// An lxapp inside a package has no host config: a system lxapp's appId still makes it a surface.
fn package_caller(lxapp_root: &Path) -> CallerClass {
    let app_id = fs::read_to_string(lxapp_root.join("lxapp.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|manifest| manifest["appId"].as_str().map(str::to_string));
    match app_id.as_deref().and_then(crate::host_assets::system_lxapp) {
        Some(_) => CallerClass::ControlSurface,
        None => CallerClass::StandardApp,
    }
}

struct HostCrate {
    src: PathBuf,
    /// Each platform `lingxia.yaml` enables, with the cargo features it turns on there.
    platforms: Vec<(String, Vec<String>)>,
    /// The framework route crate the lxapp calls, when it is a system lxapp.
    framework_routes: Option<&'static str>,
    caller: CallerClass,
}

struct LibraryRoutes {
    package: String,
    lib_name: String,
    source: RouteCrate,
    /// Reached through `lingxia` itself, which installs it; a host does not list it.
    framework: bool,
    /// A native extension's id and version.
    extension: Option<(String, String)>,
    /// A dependency of the host crate itself.
    direct: bool,
    /// Otherwise, the host crate's dependency that pulls it in.
    via: Option<String>,
}

/// Every crate in `crate_dir`'s normal dependency graph for `target` whose root declares
/// `lingxia::routes!()`. `cargo metadata` reads the lock file offline; no build runs, and a
/// target whose crates were never fetched is fetched once rather than resolving short.
fn library_route_crates(
    crate_dir: &Path,
    target: &str,
    features: &[String],
) -> Result<Vec<LibraryRoutes>> {
    let manifest = crate_dir.join("Cargo.toml");
    let declared = declared_features(&manifest)?;
    // The Windows SDK's features belong to the Windows executable, not this crate.
    let features: Vec<&str> = features
        .iter()
        .map(String::as_str)
        .filter(|feature| match feature.split_once('/') {
            Some((krate, _)) => krate != "lingxia-windows-sdk",
            None => declared.contains(*feature),
        })
        .collect();
    let metadata = |offline: bool| {
        let mut command = Command::new("cargo");
        command.args(["metadata", "--color", "never", "--format-version", "1"]);
        if offline {
            command.arg("--offline");
        }
        command
            .args(["--filter-platform", target, "--manifest-path"])
            .arg(&manifest);
        if !features.is_empty() {
            command.arg("--features").arg(features.join(","));
        }
        // Routes come from the LingXia source the build compiles, a `lingxia pin` one included.
        crate::pin::overrides::apply(&mut command, crate_dir)?;
        command.output().context("run cargo metadata")
    };
    let mut output = metadata(true)?;
    // Crates another platform needs may never have been fetched here. One online run fetches
    // them into cargo's registry, so later offline runs resolve until `Cargo.lock` changes.
    if !output.status.success() && missing_download(&String::from_utf8_lossy(&output.stderr)) {
        output = metadata(false)?;
        if !output.status.success() {
            bail!(
                "its crates are not downloaded and fetching them failed: {}",
                first_error(&output.stderr)
            );
        }
    }
    if !output.status.success() {
        bail!("cargo metadata failed: {}", first_error(&output.stderr));
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("parse cargo metadata")?;
    let packages = metadata["packages"].as_array().cloned().unwrap_or_default();
    let manifest = fs::canonicalize(&manifest).unwrap_or(manifest);
    let Some(root) = packages.iter().find(|package| {
        package["manifest_path"]
            .as_str()
            .and_then(|path| fs::canonicalize(path).ok())
            .is_some_and(|path| path == manifest)
    }) else {
        bail!("cargo metadata does not list {}", manifest.display());
    };
    let mut deps: HashMap<&str, Vec<&str>> = HashMap::new();
    for node in metadata["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let normal = node["deps"].as_array().into_iter().flatten().filter(|dep| {
            dep["dep_kinds"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind["kind"].is_null()))
        });
        deps.insert(
            node["id"].as_str().unwrap_or_default(),
            normal.filter_map(|dep| dep["pkg"].as_str()).collect(),
        );
    }
    let reach = |from: &str| {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([from]);
        while let Some(id) = queue.pop_front() {
            for dep in deps.get(id).into_iter().flatten() {
                if seen.insert(*dep) {
                    queue.push_back(dep);
                }
            }
        }
        seen
    };
    let root_id = root["id"].as_str().unwrap_or_default();
    let reachable = reach(root_id);
    let direct = deps.get(root_id).cloned().unwrap_or_default();
    let framework = packages
        .iter()
        .find(|package| package["name"] == "lingxia")
        .and_then(|package| package["id"].as_str())
        .map(reach)
        .unwrap_or_default();
    let name_of = |id: &str| {
        packages
            .iter()
            .find(|package| package["id"] == id)
            .and_then(|package| package["name"].as_str())
            .map(str::to_string)
    };
    let mut found = Vec::new();
    for package in &packages {
        let id = package["id"].as_str().unwrap_or_default();
        if id == root_id || !reachable.contains(id) {
            continue;
        }
        let uses_routes = package["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|dep| dep["name"] == "lingxia" || dep["name"] == "lingxia-native-macros");
        let lib = package["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|target| {
                target["kind"]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|kind| kind == "lib" || kind == "rlib"))
            });
        let (true, Some(lib)) = (uses_routes, lib) else {
            continue;
        };
        let Some(lib_rs) = lib["src_path"].as_str().map(PathBuf::from) else {
            continue;
        };
        if !lingxia_native_codegen::declares_routes(&lib_rs)? {
            continue;
        }
        let Some(src) = lib_rs.parent() else { continue };
        found.push(LibraryRoutes {
            package: package["name"].as_str().unwrap_or_default().to_string(),
            lib_name: lib["name"].as_str().unwrap_or_default().replace('-', "_"),
            source: RouteCrate {
                src: src.to_path_buf(),
                local: package["source"].is_null(),
            },
            framework: framework.contains(id),
            extension: package["metadata"]["lingxia"]["extension"]["id"]
                .as_str()
                .map(|ext| {
                    (
                        ext.to_string(),
                        package["version"].as_str().unwrap_or_default().to_string(),
                    )
                }),
            direct: direct.contains(&id),
            via: direct
                .iter()
                .find(|dep| reach(dep).contains(id))
                .and_then(|dep| name_of(dep)),
        });
    }
    Ok(found)
}

/// Whether an offline `cargo metadata` failed only for want of crates not yet downloaded.
fn missing_download(stderr: &str) -> bool {
    stderr.lines().any(|line| {
        line.starts_with("error: failed to download")
            || line.contains("--offline")
            || line.contains("offline mode")
    })
}

fn first_error(stderr: &[u8]) -> String {
    let stderr = String::from_utf8_lossy(stderr);
    let line = stderr
        .lines()
        .find(|line| line.starts_with("error"))
        .unwrap_or("");
    line.trim_start_matches("error: ").to_string()
}

/// The `[features]` a manifest declares; `--features` naming another fails the whole call.
fn declared_features(manifest: &Path) -> Result<BTreeSet<String>> {
    let text =
        fs::read_to_string(manifest).with_context(|| format!("read {}", manifest.display()))?;
    let table: toml::Table =
        toml::from_str(&text).with_context(|| format!("parse {}", manifest.display()))?;
    Ok(table
        .get("features")
        .and_then(toml::Value::as_table)
        .map(|features| features.keys().cloned().collect())
        .unwrap_or_default())
}

/// The first source file that reaches for a native client, if any.
fn native_caller(root: &Path) -> Result<Option<PathBuf>> {
    const MARKERS: [&str; 3] = ["page.native", "@lingxia/native", ".lingxia/native"];
    find_source(root, &[], |text| {
        MARKERS.iter().any(|marker| text.contains(marker))
    })
}

/// The first of the lxapp's own source files whose text `matches`, outside `skip` directories.
fn find_source(
    root: &Path,
    skip: &[&str],
    matches: impl Fn(&str) -> bool,
) -> Result<Option<PathBuf>> {
    const SKIP: [&str; 3] = ["node_modules", "dist", "target"];
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))?;
        for entry in entries {
            let path = entry?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if !name.starts_with('.') && !SKIP.contains(&name) && !skip.contains(&name) {
                    dirs.push(path);
                }
                continue;
            }
            let source = matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("ts" | "tsx" | "js" | "jsx" | "mjs" | "html")
            );
            if source && fs::read_to_string(&path).is_ok_and(|text| matches(&text)) {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

/// Whether `text` calls into namespace `ns` of a native client: `native.ns.route`,
/// `page.native?.ns.route`, or `native["ns"]` for a namespace that is no identifier
/// (`bar-pay`). A string such as the i18n key `'native.ns'` is not a call.
fn calls_namespace(text: &str, ns: &str) -> bool {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let quote = |c: char| matches!(c, '\'' | '"' | '`');
    text.match_indices("native").any(|(at, _)| {
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| ident(c) || quote(c))
        {
            return false;
        }
        let rest = text[at + "native".len()..].trim_start();
        let rest = rest.strip_prefix('?').unwrap_or(rest);
        let Some(rest) = rest
            .strip_prefix('.')
            .or_else(|| rest.starts_with('[').then_some(rest))
        else {
            return false;
        };
        let rest = rest.trim_start();
        if let Some(index) = rest.strip_prefix('[') {
            let index = index.trim_start();
            return ['"', '\'', '`'].into_iter().any(|q| {
                index
                    .strip_prefix(q)
                    .and_then(|key| key.strip_prefix(ns))
                    .and_then(|key| key.strip_prefix(q))
                    .is_some_and(|after| after.trim_start().starts_with(']'))
            });
        }
        rest.strip_prefix(ns).is_some_and(|after| {
            let after = after.trim_start();
            let after = after.strip_prefix('?').unwrap_or(after);
            after.starts_with('.') || after.starts_with('[')
        })
    })
}

/// The host crate, when the host ships this lxapp: a bundle, or a system lxapp.
fn host_route_source(project_root: &Path, lxapp_root: &Path) -> Result<Option<HostCrate>> {
    let config = LingXiaConfig::load(project_root)?;
    let is_this =
        |path: &str| fs::canonicalize(project_root.join(path)).is_ok_and(|p| p == lxapp_root);
    let system = SYSTEM_LXAPPS
        .into_iter()
        .find(|system| system.configured_path(&config).is_some_and(is_this));
    let bundle_id = config
        .resources
        .iter()
        .flat_map(|resources| &resources.bundles)
        .find(|bundle| {
            bundle
                .path
                .as_deref()
                .map(str::trim)
                .is_some_and(|path| !path.is_empty() && is_this(path))
        })
        .map(|bundle| bundle.app_id.as_str());
    let bundled = system.is_some() || bundle_id.is_some();
    let src = config
        .get_rust_lib_name()
        .map(|crate_dir| project_root.join(crate_dir).join("src"))
        .filter(|src| src.is_dir());
    let platforms = config
        .app
        .iter()
        .flat_map(|app| &app.platforms)
        .map(|platform| {
            let features = crate::native_features::cargo_features(
                &config.native_features_for_platform(platform),
                platform,
            );
            (platform.clone(), features)
        })
        .collect();
    let home = config
        .app
        .as_ref()
        .and_then(|app| app.home_app_id.as_deref());
    let caller = if system.is_some() {
        CallerClass::ControlSurface
    } else if home.is_some_and(|home| bundle_id == Some(home)) {
        CallerClass::ControlApp
    } else {
        CallerClass::StandardApp
    };
    Ok(src.filter(|_| bundled).map(|src| HostCrate {
        src,
        platforms,
        framework_routes: system.and_then(|system| system.route_crate),
        caller,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    const ROUTE: &str =
        "#[lingxia::native(\"demo.ping\")]\npub fn ping() -> lingxia::Result<()> { todo!() }\n";

    fn own_src(lxapp: &Path) -> Option<PathBuf> {
        route_sources(lxapp)
            .unwrap()
            .map(|sources| sources.crates[0].src.clone())
    }

    fn package(root: &Path, dir: &str, name: &str, deps: &[&str], lib: &str) {
        let deps: String = deps
            .iter()
            .map(|dep| format!("{dep} = {{ path = \"../{dep}\" }}\n"))
            .collect();
        write(
            root,
            &format!("{dir}/Cargo.toml"),
            &format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{deps}"
            ),
        );
        write(root, &format!("{dir}/src/lib.rs"), lib);
    }

    #[test]
    fn a_bundled_host_lxapp_calls_the_configured_crate() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        write(
            root,
            HOST_CONFIG_FILE,
            concat!(
                "app:\n  projectName: demo\n  controlAppId: demo\n  rustLibDir: native\n  packageId: com.example.demo\n",
                "  productName: Demo\n  productVersion: 0.0.1\n  platforms: [android]\n",
                "resources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: app\n",
            ),
        );
        write(root, "native/src/lib.rs", ROUTE);
        fs::create_dir_all(root.join("app")).unwrap();
        fs::create_dir_all(root.join("other")).unwrap();

        let src = own_src(&root.join("app")).unwrap();
        assert!(src.ends_with("native/src"), "{}", src.display());
        assert_eq!(own_src(&root.join("other")), None);
    }

    #[test]
    fn an_lxapp_inside_a_package_calls_that_package_and_a_workspace_means_none() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        write(root, "Cargo.toml", "[workspace]\nmembers = [\"shell\"]\n");
        write(root, "shell/Cargo.toml", "[package]\nname = \"shell\"\n");
        write(root, "shell/src/lib.rs", ROUTE);
        fs::create_dir_all(root.join("shell/webui")).unwrap();
        fs::create_dir_all(root.join("examples/chat")).unwrap();

        let src = own_src(&root.join("shell/webui")).unwrap();
        assert!(src.ends_with("shell/src"), "{}", src.display());
        assert_eq!(own_src(&root.join("examples/chat")), None);
    }

    #[test]
    fn library_route_crates_join_the_client_and_framework_ones_serve_the_system_lxapp_naming_them()
    {
        let temp = tempdir().unwrap();
        let root = temp.path();
        write(
            root,
            HOST_CONFIG_FILE,
            concat!(
                "app:\n  projectName: demo\n  controlAppId: demo\n  rustLibDir: native\n  packageId: com.example.demo\n",
                "  productName: Demo\n  productVersion: 0.0.1\n  platforms: [android, ios]\n",
                "browser:\n  webui:\n    path: browser\n",
                "resources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: app\n",
            ),
        );
        let routes = "lingxia::routes!();\n";
        package(
            root,
            "lingxia",
            "lingxia",
            &["lingxia-browser-shell", "term"],
            "",
        );
        // The CLI passes the host's capabilities as `lingxia/<feature>`.
        let manifest = root.join("lingxia/Cargo.toml");
        let mut text = fs::read_to_string(&manifest).unwrap();
        text.push_str(
            "\n[features]\nstandard = []\nwebview = []\nwebview-input = []\nbrowser-shell = []\n",
        );
        fs::write(manifest, text).unwrap();
        package(
            root,
            "lingxia-browser-shell",
            "lingxia-browser-shell",
            &["lingxia-native-macros"],
            routes,
        );
        package(root, "term", "term", &["lingxia-native-macros"], routes);
        package(
            root,
            "lingxia-native-macros",
            "lingxia-native-macros",
            &[],
            "",
        );
        package(root, "notes-core", "notes-core", &["lingxia"], routes);
        package(root, "plain", "plain", &["lingxia"], "");
        let host = |listed: &str| {
            let lib = format!("lingxia::host!(App{listed});\n{ROUTE}");
            package(
                root,
                "native",
                "demo",
                &["lingxia", "notes-core", "plain"],
                &lib,
            );
            // Linked on iOS only: the union over enabled platforms still finds it.
            let manifest = root.join("native/Cargo.toml");
            let mut text = fs::read_to_string(&manifest).unwrap();
            text.push_str(
                "\n[target.'cfg(target_os = \"ios\")'.dependencies]\nios-notes = { path = \"../ios-notes\" }\n",
            );
            fs::write(manifest, text).unwrap();
        };
        package(root, "ios-notes", "ios-notes", &["lingxia"], routes);
        fs::create_dir_all(root.join("app")).unwrap();
        fs::create_dir_all(root.join("browser")).unwrap();
        let crates = |lxapp: &str| -> (Vec<String>, Vec<String>) {
            let sources = route_sources(&root.join(lxapp)).unwrap().unwrap();
            assert!(sources.skipped.is_empty(), "{:?}", sources.skipped);
            let names = sources.crates.iter().map(|c| {
                let dir = c.src.parent().unwrap().file_name().unwrap();
                dir.to_string_lossy().into_owned()
            });
            (names.collect(), sources.unlisted)
        };

        host(", routes = [notes_core, ios_notes]");
        let class = |lxapp: &str| route_sources(&root.join(lxapp)).unwrap().unwrap().caller;
        assert_eq!(class("app"), CallerClass::ControlApp);
        assert_eq!(class("browser"), CallerClass::ControlSurface);
        assert_eq!(
            crates("app"),
            (
                vec!["native".into(), "ios-notes".into(), "notes-core".into()],
                vec![]
            )
        );
        assert_eq!(
            crates("browser"),
            (
                vec![
                    "native".into(),
                    "ios-notes".into(),
                    "lingxia-browser-shell".into(),
                    "notes-core".into()
                ],
                vec![]
            )
        );

        host("");
        assert_eq!(
            crates("app"),
            (
                vec!["native".into()],
                vec!["ios-notes".into(), "notes-core".into()]
            )
        );
    }

    #[test]
    fn extensions_join_the_client_unlisted_and_a_bundled_lxapp_needs_them_linked() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        write(
            root,
            HOST_CONFIG_FILE,
            concat!(
                "app:\n  projectName: demo\n  controlAppId: demo\n  rustLibDir: native\n  packageId: com.example.demo\n",
                "  productName: Demo\n  productVersion: 0.0.1\n  platforms: [android]\n",
                "resources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: app\n",
            ),
        );
        let extension = |dir: &str, id: &str, version: &str| {
            package(root, dir, dir, &["lingxia"], "lingxia::routes!();\n");
            let manifest = root.join(dir).join("Cargo.toml");
            let text = fs::read_to_string(&manifest)
                .unwrap()
                .replacen("version = \"0.1.0\"", &format!("version = \"{version}\""), 1)
                .replacen(
                    "edition = \"2024\"\n",
                    &format!(
                        "edition = \"2024\"\nlinks = \"{id}\"\n\n[package.metadata.lingxia.extension]\nid = \"{id}\"\n"
                    ),
                    1,
                );
            fs::write(manifest, text).unwrap();
            write(root, &format!("{dir}/build.rs"), "fn main() {}\n");
        };
        package(root, "lingxia", "lingxia", &[], "");
        // The CLI passes the host's capabilities as `lingxia/<feature>`.
        let manifest = root.join("lingxia/Cargo.toml");
        let mut text = fs::read_to_string(&manifest).unwrap();
        text.push_str("\n[features]\nstandard = []\nwebview = []\nwebview-input = []\n");
        fs::write(manifest, text).unwrap();
        extension("scanner", "com.foo.scanner", "1.4.2");
        extension("deep", "com.foo.deep", "1.0.0");
        package(root, "middle", "middle", &["deep"], "");
        package(
            root,
            "native",
            "demo",
            &["lingxia", "scanner", "middle"],
            &format!("lingxia::host!(App);\n{ROUTE}"),
        );
        let app = root.join("app");
        fs::create_dir_all(&app).unwrap();

        let sources = route_sources(&app).unwrap().unwrap();
        assert!(sources.skipped.is_empty(), "{:?}", sources.skipped);
        let names: Vec<String> = sources
            .crates
            .iter()
            .map(|c| {
                let dir = c.src.parent().unwrap().file_name().unwrap();
                dir.to_string_lossy().into_owned()
            })
            .collect();
        assert_eq!(names, ["native", "scanner"]);
        assert!(sources.unlisted.is_empty(), "{:?}", sources.unlisted);
        assert_eq!(sources.indirect, [("deep".into(), "middle".into())]);

        let needs = |extensions: &str| {
            fs::write(
                app.join("lxapp.json"),
                format!(r#"{{"appId":"demo","nativeExtensions":{extensions}}}"#),
            )
            .unwrap();
            check_native_extensions(&app, &sources).map_err(|err| err.to_string())
        };
        needs(r#"{"com.foo.scanner":"1.3"}"#).unwrap();
        let newer = needs(r#"{"com.foo.scanner":"1.5"}"#).unwrap_err();
        assert!(
            newer.contains("host crate links 1.4.2 on android"),
            "{newer}"
        );
        let unversioned = needs(r#"{"com.foo.scanner":"1.3.beta"}"#).unwrap_err();
        assert!(
            unversioned.contains("1.3.beta") && !unversioned.contains(" on android"),
            "{unversioned}"
        );
        let missing = needs(r#"{"com.foo.deep":"1.0"}"#).unwrap_err();
        assert!(
            missing.contains("com.foo.deep 1.0, and the host crate does not depend on it"),
            "{missing}"
        );

        // Android is a mobile host: an extension only desktops must link does not bind it.
        needs(r#"{"com.foo.deep":{"version":"1.0","on":["desktop"]}}"#).unwrap();
        let bound = needs(r#"{"com.foo.deep":{"version":"1.0","on":["mobile"]}}"#).unwrap_err();
        assert!(
            bound.contains("com.foo.deep 1.0") && bound.contains("on android"),
            "{bound}"
        );
        let unknown = needs(r#"{"com.foo.deep":{"version":"1.0","on":["tv"]}}"#).unwrap_err();
        assert!(unknown.contains("\"mobile\" or \"desktop\""), "{unknown}");

        // Calling a linked extension it does not require is an error naming the entry to add;
        // mocks never ship, so theirs do not count.
        write(root, "app/mocks/index.ts", "native.scanner.scan();\n");
        write(
            root,
            "app/pages/home/index.ts",
            "const scan = notnative.scanner;\n",
        );
        needs("{}").unwrap();
        write(
            root,
            "app/pages/home/index.ts",
            "await page.native?.\n  scanner.scan();\n",
        );
        let undeclared = needs("{}").unwrap_err();
        assert!(
            undeclared.contains("pages/home/index.ts calls `native.scanner`")
                && undeclared.contains(r#""nativeExtensions": { "com.foo.scanner": "1.4" }"#),
            "{undeclared}"
        );
        needs(r#"{"com.foo.scanner":"1.4"}"#).unwrap();
    }

    #[test]
    fn a_suggested_requirement_names_the_classes_that_link_it_throughout() {
        let linked = |platforms: &[&str]| -> Vec<(String, BTreeMap<String, String>)> {
            ["android", "ios", "macos", "windows"]
                .iter()
                .map(|p| {
                    let mut ids = BTreeMap::new();
                    if platforms.contains(p) {
                        ids.insert("com.foo.indexer".to_string(), format!("1.{}.0", p.len()));
                    }
                    (p.to_string(), ids)
                })
                .collect()
        };
        let need = |platforms: &[&str]| {
            let on: Vec<(&str, &str)> = platforms.iter().map(|p| (*p, "1.2.0")).collect();
            suggested_need("com.foo.indexer", &on, &linked(platforms))
        };
        assert_eq!(
            need(&["android", "ios", "macos", "windows"]),
            r#""nativeExtensions": { "com.foo.indexer": "1.2" }"#
        );
        assert_eq!(
            need(&["macos", "windows"]),
            r#""nativeExtensions": { "com.foo.indexer": { "version": "1.2", "on": ["desktop"] } }"#
        );
        // macOS alone covers no class: the plain entry, and the link check names Windows.
        assert_eq!(
            need(&["macos"]),
            r#""nativeExtensions": { "com.foo.indexer": "1.2" }"#
        );
        assert!(calls_namespace("window.native.indexer.query()", "indexer"));
        assert!(!calls_namespace("native.indexers.query()", "indexer"));
        assert!(!calls_namespace("lxnative.indexer.query()", "indexer"));
        assert!(calls_namespace(
            "const q = native.indexer?.query;",
            "indexer"
        ));
        assert!(!calls_namespace("t('native.indexer')", "indexer"));
        assert!(!calls_namespace("t('native.indexer.title')", "indexer"));
        assert!(calls_namespace(r#"native["bar-pay"].charge()"#, "bar-pay"));
        assert!(calls_namespace(
            "page.native?.['bar-pay'].charge()",
            "bar-pay"
        ));
        assert!(!calls_namespace(
            r#"native["bar-pays"].charge()"#,
            "bar-pay"
        ));
        assert!(!calls_namespace(r#"t("native['bar-pay']")"#, "bar-pay"));
    }

    #[test]
    fn only_undownloaded_crates_send_metadata_online() {
        assert!(missing_download(
            "warning: patch unused\nerror: failed to download `schannel v0.1.30`\n\nCaused by:\n"
        ));
        assert!(missing_download(
            "error: failed to get `x` as a dependency\n  attempting to make an HTTP request, but --offline was specified\n"
        ));
        assert!(!missing_download(
            "error: the package 'native' does not contain this feature: windows\n"
        ));
    }

    #[test]
    fn an_lxapp_that_calls_natives_without_a_crate_is_an_error() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        write(root, "Cargo.toml", "[workspace]\n");
        write(root, "chat/lxapp.json", "{\"appId\": \"chat\"}");
        write(root, "chat/node_modules/x/index.ts", "page.native.x()");
        write(root, "chat/pages/home/index.ts", "export const a = 1;\n");
        assert_eq!(native_caller(&root.join("chat")).unwrap(), None);

        write(
            root,
            "chat/pages/home/index.ts",
            "import type { Rename } from '@lingxia/native';\n",
        );
        let file = native_caller(&root.join("chat")).unwrap().unwrap();
        assert!(file.ends_with("pages/home/index.ts"), "{}", file.display());
    }
}
