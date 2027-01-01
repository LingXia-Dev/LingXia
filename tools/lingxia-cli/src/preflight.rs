//! What a build needs on disk before it starts, so a fresh clone builds as far as an
//! old checkout: the npm dependencies of every lxapp it builds, the LingXia workspace
//! packages those lxapps link (their `dist`), and, in a LingXia source tree, the SDK
//! resources that are generated rather than committed. Each step runs only when its
//! output is missing or older than its inputs.
use crate::config::LingXiaConfig;
use crate::platform::detector::PlatformType;
use anyhow::{Context, Result, anyhow, bail};
use colored::Colorize;
use lingxia_control_protocol::dev_session::compat;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::SystemTime;

/// npm roots and workspaces already brought up to date by this process.
static READY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Every input that `@lingxia/*` packages and SDK resources are built from lives outside
/// these; `tests` and `docs` change nothing a build emits.
const UNBUILT_DIRS: [&str; 6] = [
    "node_modules",
    "dist",
    "tests",
    "test-results",
    "docs",
    "target",
];

/// Prepare a host project for building `platforms`: dependencies of every lxapp it bundles,
/// the workspace packages they link and, with `sdk_resources`, the generated SDK resources.
pub(crate) fn host(
    project_root: &Path,
    config: &LingXiaConfig,
    platforms: &[PlatformType],
    ci: bool,
    sdk_resources: bool,
) -> Result<()> {
    // A pinned commit reaches cargo only through the root workspace; say so before any work.
    crate::pin::patched_pin(project_root)?;
    let roots = host_lxapp_roots(project_root, config, platforms);
    // `lingxia:prepare` runs before dependency installation.
    for root in &roots {
        crate::build_prepare::prepare(root)?;
    }
    prepare(&clean(project_root), &roots, ci)?;
    // Before the native build; a plugin's packages are installed and checked by its own build.
    for root in &roots {
        crate::compat::ensure_project(root)?;
    }
    if sdk_resources {
        self::sdk_resources(project_root, platforms)?;
    }
    Ok(())
}

/// Generate the SDK resources a source-tree build of `platforms` compiles; outside a LingXia
/// source tree the SDK ships them.
pub(crate) fn sdk_resources(project_root: &Path, platforms: &[PlatformType]) -> Result<()> {
    match crate::platform::lingxia_workspace_root(project_root) {
        Some(repo) => ensure_sdk_resources(&repo, platforms),
        None => Ok(()),
    }
}

/// Prepare one lxapp for its own build.
pub(crate) fn lxapp(root: &Path, ci: bool) -> Result<()> {
    let root = clean(root);
    prepare(&root, std::slice::from_ref(&root), ci)
}

/// `project_root` and `lxapp_roots` are canonical, so each folder has one key in [`READY`].
fn prepare(project_root: &Path, lxapp_roots: &[PathBuf], ci: bool) -> Result<()> {
    let mut workspaces: Vec<PathBuf> = crate::platform::lingxia_workspace_root(project_root)
        .map(|repo| repo.join("packages"))
        .filter(|packages| packages.join("package.json").is_file())
        .into_iter()
        .collect();
    let mut npm_roots = workspaces.clone();
    for root in lxapp_roots {
        if let Some(npm_root) = npm_root(root)
            && !npm_roots.contains(&npm_root)
        {
            npm_roots.push(npm_root);
        }
    }
    ensure_installed(&npm_roots, ci)?;
    // A project outside the repository can link a checkout's packages; only now that its
    // `node_modules` exist can they be followed.
    for root in lxapp_roots {
        for packages in linked_workspaces(root) {
            if !workspaces.contains(&packages) {
                ensure_installed(std::slice::from_ref(&packages), ci)?;
                workspaces.push(packages);
            }
        }
    }
    for packages in &workspaces {
        ensure_workspace_built(packages)?;
    }
    Ok(())
}

fn already_ready(key: &Path) -> bool {
    READY
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|ready| ready.contains(key))
}

fn mark_ready(key: &Path) {
    READY
        .lock()
        .unwrap()
        .get_or_insert_with(HashSet::new)
        .insert(key.to_path_buf());
}

/// The lxapp source directories a host build compiles for `platforms`: path bundles and
/// the system lxapps it configures by path. Prebuilt bundles are copied, not built.
fn host_lxapp_roots(
    project_root: &Path,
    config: &LingXiaConfig,
    platforms: &[PlatformType],
) -> Vec<PathBuf> {
    let bundles = config
        .resources
        .iter()
        .flat_map(|resources| &resources.bundles)
        .filter_map(|bundle| bundle.path.as_deref());
    let browser = (config.browser_system_pages_enabled()
        && platforms
            .iter()
            .any(|platform| config.browser_enabled_for(platform.as_str())))
    .then(|| crate::host_assets::BROWSER_WEBUI.configured_path(config))
    .flatten();
    let terminal = platforms
        .iter()
        .any(|platform| config.terminal_enabled(platform.as_str()))
        .then(|| crate::host_assets::TERMINAL_SETTINGS.configured_path(config))
        .flatten();
    let mut roots: Vec<PathBuf> = Vec::new();
    for path in bundles.chain(browser).chain(terminal) {
        let root = clean(&project_root.join(path));
        if root.join("lxapp.json").is_file()
            && !crate::lxapp::is_built_bundle_dir(&root)
            && !roots.contains(&root)
        {
            roots.push(root);
        }
    }
    roots
}

/// `a/b/../c` as `a/c`, so one folder reached two ways is installed once.
fn clean(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Where the install runs for an lxapp: the npm workspace it belongs to, else itself when it
/// declares dependencies. pnpm finds its own workspace from there.
fn npm_root(lxapp_root: &Path) -> Option<PathBuf> {
    if compat::pnpm_root(lxapp_root).is_none()
        && let Some(workspace) = enclosing_workspace(lxapp_root)
    {
        return Some(workspace);
    }
    let package = read_json(&lxapp_root.join("package.json"))?;
    let declares = ["dependencies", "devDependencies"].iter().any(|key| {
        package[key]
            .as_object()
            .is_some_and(|deps| !deps.is_empty())
    });
    declares.then(|| lxapp_root.to_path_buf())
}

/// The nearest ancestor whose `package.json` lists `dir` among its workspaces.
fn enclosing_workspace(dir: &Path) -> Option<PathBuf> {
    for ancestor in dir.ancestors().skip(1) {
        let Some(package) = read_json(&ancestor.join("package.json")) else {
            continue;
        };
        let relative = dir.strip_prefix(ancestor).ok()?;
        if workspace_patterns(&package)
            .iter()
            .any(|pattern| pattern_matches(pattern, relative))
        {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn workspace_patterns(package: &serde_json::Value) -> Vec<String> {
    let list = match &package["workspaces"] {
        serde_json::Value::Array(list) => list,
        serde_json::Value::Object(object) => match object.get("packages") {
            Some(serde_json::Value::Array(list)) => list,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    list.iter()
        .filter_map(|pattern| pattern.as_str())
        .map(|pattern| {
            pattern
                .trim_start_matches("./")
                .trim_end_matches('/')
                .to_string()
        })
        .collect()
}

/// npm's workspace globs as the repository uses them: `*` stands for one path segment.
fn pattern_matches(pattern: &str, relative: &Path) -> bool {
    let segments: Vec<&str> = relative
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .collect();
    let parts: Vec<&str> = pattern.split('/').collect();
    parts.len() == segments.len()
        && parts
            .iter()
            .zip(&segments)
            .all(|(part, segment)| *part == "*" || part == segment)
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// What npm or pnpm writes at each install of `npm_root`.
fn install_record(npm_root: &Path) -> PathBuf {
    match compat::pnpm_root(npm_root) {
        Some(workspace) => workspace.join("node_modules/.modules.yaml"),
        None => npm_root.join("node_modules/.package-lock.json"),
    }
}

/// Why an npm root needs an install, or `None` when its `node_modules` is current by its
/// [`install_record`]. Without a lockfile another package manager may own `node_modules`, so only
/// its absence counts.
fn install_reason(npm_root: &Path) -> Option<&'static str> {
    if let Some(workspace) = compat::pnpm_root(npm_root) {
        let record = install_record(npm_root);
        if !record.is_file() {
            return Some("node_modules missing");
        }
        return stale(
            &[
                npm_root.join("package.json"),
                workspace.join("pnpm-lock.yaml"),
            ],
            &[record],
        )
        .then_some("node_modules older than pnpm-lock.yaml");
    }
    let modules = npm_root.join("node_modules");
    if !modules.is_dir() {
        return Some("node_modules missing");
    }
    let lock = npm_root.join("package-lock.json");
    if !lock.is_file() {
        return None;
    }
    stale(
        &[npm_root.join("package.json"), lock],
        &[install_record(npm_root)],
    )
    .then_some("node_modules older than package-lock.json")
}

/// Install every root that needs it; one error names every folder whose install failed.
fn ensure_installed(npm_roots: &[PathBuf], ci: bool) -> Result<()> {
    let mut failures = Vec::new();
    for root in npm_roots {
        if already_ready(root) {
            continue;
        }
        if let Some(reason) = install_reason(root) {
            match crate::npm::install(root, ci, reason) {
                // An install that changed nothing leaves its record alone; date it so the next
                // run skips.
                Ok(()) => {
                    let record = install_record(root);
                    if record.is_file() {
                        let _ = touch(&record);
                    }
                }
                Err(error) => {
                    failures.push(format!("{}: {error:#}", root.display()));
                    continue;
                }
            }
        }
        mark_ready(root);
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(anyhow!(
        "installing packages failed in {} folder{}:\n{}",
        failures.len(),
        if failures.len() == 1 { "" } else { "s" },
        failures.join("\n")
    ))
}

/// Create `path` if needed and date it now; rewriting an empty file would not move its time.
fn touch(path: &Path) -> std::io::Result<()> {
    fs::File::options()
        .create(true)
        .append(true)
        .open(path)?
        .set_modified(SystemTime::now())
}

/// LingXia `packages/` workspaces an lxapp links its `@lingxia/*` packages from.
fn linked_workspaces(lxapp_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(lxapp_root.join("node_modules/@lingxia")) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(target) = dunce::canonicalize(entry.path()) else {
            continue;
        };
        if let Some(packages) = lingxia_packages(&target)
            && !found.contains(&packages)
        {
            found.push(packages);
        }
    }
    found
}

/// The LingXia checkout's `packages/` workspace that `path` lies in.
fn lingxia_packages(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "packages"))
        .filter(|packages| {
            packages.join("package.json").is_file()
                && packages
                    .parent()
                    .is_some_and(|repo| repo.join("lingxia-sdk").is_dir())
        })
        .map(Path::to_path_buf)
}

/// Written into a member's `dist` after this CLI built it. A build can also write beside
/// `dist` (a copied runtime file), so the stamp, not `dist` itself, dates the build.
const BUILT_STAMP: &str = ".lingxia-built";

/// A workspace member that has a `build` script.
struct Member {
    name: String,
    dir: PathBuf,
    depends_on: Vec<String>,
}

fn build_members(packages: &Path) -> Vec<Member> {
    let Some(workspace) = read_json(&packages.join("package.json")) else {
        return Vec::new();
    };
    let mut members = Vec::new();
    for pattern in workspace_patterns(&workspace) {
        let mut dirs = vec![packages.to_path_buf()];
        for part in pattern.split('/') {
            dirs = dirs
                .into_iter()
                .flat_map(|dir| match part {
                    "*" => fs::read_dir(&dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.is_dir())
                        .collect::<Vec<_>>(),
                    name => vec![dir.join(name)],
                })
                .collect();
        }
        dirs.sort();
        for dir in dirs {
            let Some(package) = read_json(&dir.join("package.json")) else {
                continue;
            };
            let (Some(name), true) = (
                package["name"].as_str(),
                package["scripts"]["build"].is_string(),
            ) else {
                continue;
            };
            let depends_on = ["dependencies", "devDependencies", "peerDependencies"]
                .iter()
                .filter_map(|key| package[key].as_object())
                .flat_map(|deps| deps.keys().cloned())
                .collect();
            members.push(Member {
                name: name.to_string(),
                dir,
                depends_on,
            });
        }
    }
    members
}

/// The members to rebuild, in build order: each stale one, then whatever depends on it.
fn rebuild_order(members: &[Member], stale: &[bool]) -> Vec<usize> {
    let mut wanted: Vec<bool> = stale.to_vec();
    loop {
        let mut grew = false;
        for (index, member) in members.iter().enumerate() {
            if !wanted[index]
                && members
                    .iter()
                    .zip(&wanted)
                    .any(|(other, &rebuilt)| rebuilt && member.depends_on.contains(&other.name))
            {
                wanted[index] = true;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let mut order = Vec::new();
    let mut placed = vec![false; members.len()];
    while order.len() < wanted.iter().filter(|&&w| w).count() {
        let before = order.len();
        for (index, member) in members.iter().enumerate() {
            let ready = wanted[index]
                && !placed[index]
                && members.iter().enumerate().all(|(other, candidate)| {
                    !wanted[other] || placed[other] || !member.depends_on.contains(&candidate.name)
                });
            if ready {
                placed[index] = true;
                order.push(index);
            }
        }
        if order.len() == before {
            // A dependency cycle: build the rest in workspace order.
            order.extend((0..members.len()).filter(|&index| wanted[index] && !placed[index]));
            break;
        }
    }
    order
}

/// A workspace member that builds files an app compiles from, which a save under `src`
/// rebuilds during a dev session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkedBuild {
    pub packages: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    pub src: PathBuf,
}

/// The LingXia workspace members that build any of `files` (an app's inputs outside it).
pub(crate) fn linked_builds<'a>(files: impl IntoIterator<Item = &'a Path>) -> Vec<LinkedBuild> {
    let mut workspaces: Vec<(PathBuf, Vec<Member>)> = Vec::new();
    let mut found: Vec<LinkedBuild> = Vec::new();
    for file in files {
        let file = resolved(file);
        let Some(packages) = lingxia_packages(&file) else {
            continue;
        };
        let index = match workspaces.iter().position(|(known, _)| *known == packages) {
            Some(index) => index,
            None => {
                let members = build_members(&packages);
                workspaces.push((packages.clone(), members));
                workspaces.len() - 1
            }
        };
        let Some(member) = workspaces[index].1.iter().find(|member| {
            file.starts_with(&member.dir) && !file.starts_with(member.dir.join("src"))
        }) else {
            continue;
        };
        if !found.iter().any(|build| build.dir == member.dir) {
            found.push(LinkedBuild {
                packages,
                name: member.name.clone(),
                dir: member.dir.clone(),
                src: member.dir.join("src"),
            });
        }
    }
    found
}

/// Rebuild the member `name` of the workspace at `packages`, and what depends on it; returns
/// the members built, in order.
pub(crate) fn rebuild_member(packages: &Path, name: &str) -> Result<Vec<String>> {
    let members = build_members(packages);
    let saved: Vec<bool> = members.iter().map(|member| member.name == name).collect();
    let order = rebuild_order(&members, &saved);
    build_round(packages, &members, &order, &saved)?;
    Ok(order
        .iter()
        .map(|&index| members[index].name.clone())
        .collect())
}

/// `path` resolved through its nearest existing ancestor, so a file a build has yet to write
/// compares with the members' canonical directories.
fn resolved(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => resolved(parent).join(name),
        _ => path.to_path_buf(),
    })
}

/// Build the workspace members whose `dist` is missing or older than their sources.
fn ensure_workspace_built(packages: &Path) -> Result<()> {
    let key = packages.join("dist");
    if already_ready(&key) {
        return Ok(());
    }
    let members = build_members(packages);
    let stale: Vec<bool> = members
        .iter()
        .map(|member| {
            stale(
                std::slice::from_ref(&member.dir),
                &[member.dir.join("dist").join(BUILT_STAMP)],
            )
        })
        .collect();
    let order = rebuild_order(&members, &stale);
    build_round(packages, &members, &order, &stale)?;
    mark_ready(&key);
    Ok(())
}

/// Build `order` of `members`, then date every member's `dist` as built here.
fn build_round(packages: &Path, members: &[Member], order: &[usize], stale: &[bool]) -> Result<()> {
    for &index in order {
        let member = &members[index];
        let dist = member.dir.join("dist");
        let reason = if !dist.is_dir() {
            "dist missing"
        } else if !dist.join(BUILT_STAMP).is_file() {
            "dist not built here"
        } else if stale[index] {
            "sources changed"
        } else {
            "a dependency was rebuilt"
        };
        println!("  {} building {} ({reason})", "▸".cyan(), member.name);
        let output = Command::new(crate::npm::command())
            .args(["run", "build", "--workspace", &member.name])
            .current_dir(packages)
            .stdin(Stdio::null())
            .output()
            .context("cannot start npm; install Node.js")?;
        if !output.status.success() {
            let mut log = output.stdout;
            log.extend_from_slice(&output.stderr);
            bail!(
                "building {} in {} failed:\n{}",
                member.name,
                packages.display(),
                crate::npm::tail(&String::from_utf8_lossy(&log), 12)
            );
        }
        if !dist.is_dir() {
            bail!("building {} wrote no dist", member.name);
        }
    }
    // Dated only after the whole round: a member's npm lifecycle can rebuild another
    // (`prebuild`), rewriting files beside its `dist`.
    if !order.is_empty() {
        for member in members {
            let dist = member.dir.join("dist");
            if dist.is_dir() {
                touch(&dist.join(BUILT_STAMP))?;
            }
        }
    }
    Ok(())
}

/// Generated SDK resources a source-tree build compiles: icons from `design/icons/svg` and
/// strings from `i18n/`. Windows embeds committed SVGs and needs none.
fn ensure_sdk_resources(repo: &Path, platforms: &[PlatformType]) -> Result<()> {
    let mut done = Vec::new();
    for platform in platforms {
        let Some(sdk) = SdkResources::of(repo, platform) else {
            continue;
        };
        if done.contains(&sdk.name) {
            continue;
        }
        done.push(sdk.name);
        sdk.ensure(repo)?;
    }
    Ok(())
}

struct SdkResources {
    name: &'static str,
    icons: PathBuf,
    /// What each `<name>.svg` becomes in `icons`; the folder may hold committed files too.
    icon_ext: &'static str,
    strings_root: PathBuf,
    /// The base-language strings file the i18n generator writes under `strings_root`.
    strings: PathBuf,
}

impl SdkResources {
    fn of(repo: &Path, platform: &PlatformType) -> Option<Self> {
        let (name, root, icons, icon_ext, strings) = match platform {
            PlatformType::Android => (
                "Android",
                "lingxia-sdk/android/lingxia/src/main/res",
                "drawable",
                "xml",
                "values/strings.xml",
            ),
            PlatformType::Ios | PlatformType::MacOs => (
                "Apple",
                "lingxia-sdk/apple/Sources/Resources",
                "icons",
                "pdf",
                "en.lproj/Localizable.strings",
            ),
            PlatformType::Harmony => (
                "HarmonyOS",
                "lingxia-sdk/harmony/lingxia/src/main/resources",
                "rawfile/icons",
                "svg",
                "base/element/string.json",
            ),
            PlatformType::Windows => return None,
        };
        let root = repo.join(root);
        Some(Self {
            name,
            icons: root.join(icons),
            icon_ext,
            strings: root.join(strings),
            strings_root: root,
        })
    }

    /// Whether some SVG has no output in `icons`, or a newer one than its output.
    fn icons_stale(&self, svg: &Path) -> bool {
        let Ok(entries) = fs::read_dir(svg) else {
            return false;
        };
        entries.flatten().map(|entry| entry.path()).any(|source| {
            let (Some(stem), Some("svg")) = (
                source.file_stem(),
                source.extension().and_then(|ext| ext.to_str()),
            ) else {
                return false;
            };
            let output = self.icons.join(stem).with_extension(self.icon_ext);
            stale(std::slice::from_ref(&source), &[output])
        })
    }

    fn ensure(&self, repo: &Path) -> Result<()> {
        let svg = repo.join("design/icons/svg");
        if self.icons_stale(&svg) {
            println!("  {} generating {} SDK icons", "▸".cyan(), self.name);
            let out = Some(self.icons.clone());
            let (mut ios_out, mut android_out, mut harmony_out) = (None, None, None);
            match self.name {
                "Android" => android_out = out,
                "Apple" => ios_out = out,
                _ => harmony_out = out,
            }
            crate::r#gen::icons::run(crate::r#gen::icons::IconsConfig {
                input: svg,
                ios_out,
                android_out,
                harmony_out,
                windows_out: None,
                windows_png_size: 64,
            })
            .with_context(|| format!("generating the {} SDK icons", self.name))?;
        }
        let i18n = repo.join("i18n");
        if stale(
            std::slice::from_ref(&i18n),
            std::slice::from_ref(&self.strings),
        ) {
            println!("  {} generating {} SDK strings", "▸".cyan(), self.name);
            let out = Some(self.strings_root.clone());
            let mut config = crate::r#gen::i18n::I18nConfig {
                input: i18n,
                no_rust: true,
                no_view: true,
                no_liuli: true,
                no_android: true,
                no_ios: true,
                no_harmony: true,
                ..Default::default()
            };
            match self.name {
                "Android" => (config.no_android, config.android_out) = (false, out),
                "Apple" => (config.no_ios, config.ios_out) = (false, out),
                _ => (config.no_harmony, config.harmony_out) = (false, out),
            }
            crate::r#gen::i18n::run(config)
                .with_context(|| format!("generating the {} SDK strings", self.name))?;
        }
        Ok(())
    }
}

/// Whether `outputs` must be made again: one is missing (an empty directory counts), or a
/// file under `inputs` is newer than the newest file of some output. Inputs skip
/// [`UNBUILT_DIRS`] and dot-entries.
fn stale(inputs: &[PathBuf], outputs: &[PathBuf]) -> bool {
    let newest_input = inputs.iter().filter_map(|input| newest(input, true)).max();
    outputs.iter().any(|output| match newest(output, false) {
        None => true,
        Some(built) => newest_input.is_some_and(|input| input > built),
    })
}

/// The newest modification time of `path` or any file under it; `None` when there is no file.
fn newest(path: &Path, skip_unbuilt: bool) -> Option<SystemTime> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_dir() {
        return metadata.modified().ok();
    }
    fs::read_dir(path)
        .ok()?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            !(skip_unbuilt && (name.starts_with('.') || UNBUILT_DIRS.contains(&name.as_ref())))
        })
        .filter_map(|entry| newest(&entry.path(), skip_unbuilt))
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn write(root: &Path, relative: &str, content: &str) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn age(path: &Path, seconds_ago: u64) {
        let time = SystemTime::now() - Duration::from_secs(seconds_ago);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    #[test]
    fn a_host_builds_its_path_bundles_and_the_system_lxapps_its_platforms_use() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        for dir in [
            "host/lxapp",
            "host/browser",
            "host/terminal-settings",
            "shared/web",
        ] {
            write(
                root,
                &format!("{dir}/lxapp.json"),
                r#"{"appId":"x","pages":[]}"#,
            );
        }
        let config: LingXiaConfig = serde_yaml_ng::from_str(
            "app:\n  projectName: demo\n  productName: Demo\n  productVersion: 1.0.0\n  platforms: [android, macos]\n\
             capabilities:\n  browser: true\n  terminal: true\n\
             browser:\n  webui:\n    path: browser\n\
             terminal:\n  settings:\n    path: terminal-settings\n\
             resources:\n  bundles:\n\
             \x20   - {appId: home, path: lxapp}\n\
             \x20   - {appId: web, path: ../shared/web}\n\
             \x20   - {appId: again, path: ./lxapp}\n\
             \x20   - {appId: pkg, package: '@demo/pkg'}\n",
        )
        .unwrap();
        let host = root.join("host");
        let names = |platforms: &[PlatformType]| -> Vec<String> {
            host_lxapp_roots(&host, &config, platforms)
                .iter()
                .map(|path| {
                    let path = path.strip_prefix(clean(root)).unwrap();
                    path.to_string_lossy().replace('\\', "/")
                })
                .collect()
        };
        assert_eq!(
            names(&[PlatformType::MacOs]),
            [
                "host/lxapp",
                "shared/web",
                "host/browser",
                "host/terminal-settings"
            ]
        );
        // The terminal is desktop-only, so a phone build does not build its settings.
        assert_eq!(
            names(&[PlatformType::Android]),
            ["host/lxapp", "shared/web", "host/browser"]
        );
    }

    #[test]
    fn an_lxapp_installs_in_its_npm_workspace_or_in_itself() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(
            root,
            "packages/package.json",
            r#"{"private":true,"workspaces":["*","liuli/*"]}"#,
        );
        write(
            root,
            "packages/liuli/gallery/package.json",
            r#"{"dependencies":{"a":"*"}}"#,
        );
        write(root, "packages/liuli/gallery/nested/app/package.json", "{}");
        write(
            root,
            "examples/app/package.json",
            r#"{"devDependencies":{"b":"1"}}"#,
        );
        write(root, "examples/bare/package.json", r#"{"dependencies":{}}"#);
        let at = |relative: &str| npm_root(&root.join(relative));
        assert_eq!(at("packages/liuli/gallery"), Some(root.join("packages")));
        assert_eq!(at("examples/app"), Some(root.join("examples/app")));
        assert_eq!(at("examples/bare"), None, "nothing to install");
        assert_eq!(at("examples/missing"), None);
        assert_eq!(
            at("packages/liuli/gallery/nested/app"),
            None,
            "`liuli/*` is one level deep"
        );
    }

    #[test]
    fn node_modules_is_reinstalled_once_older_than_the_lockfile() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let manifest = write(root, "package.json", "{}");
        let lock = write(root, "package-lock.json", "{}");
        assert_eq!(install_reason(root), Some("node_modules missing"));
        fs::create_dir(root.join("node_modules")).unwrap();
        assert!(install_reason(root).is_some(), "no install record");
        let record = write(root, "node_modules/.package-lock.json", "{}");
        age(&manifest, 60);
        age(&lock, 60);
        assert_eq!(install_reason(root), None);
        age(&record, 120);
        assert_eq!(
            install_reason(root),
            Some("node_modules older than package-lock.json")
        );
        // Without npm's lockfile, an existing node_modules belongs to whoever made it.
        fs::remove_file(&lock).unwrap();
        assert_eq!(install_reason(root), None);
    }

    #[test]
    fn a_member_of_a_pnpm_workspace_follows_the_lockfile_and_record_of_its_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let app = root.join("apps/one");
        write(root, "package.json", r#"{"workspaces":["apps/*"]}"#);
        let manifest = write(&app, "package.json", r#"{"dependencies":{"a":"1"}}"#);
        let lock = write(root, "pnpm-lock.yaml", "");
        assert_eq!(npm_root(&app), Some(app.clone()));
        assert_eq!(install_reason(&app), Some("node_modules missing"));
        let record = write(root, "node_modules/.modules.yaml", "{}");
        age(&manifest, 60);
        age(&lock, 60);
        assert_eq!(install_reason(&app), None);
        age(&record, 120);
        assert_eq!(
            install_reason(&app),
            Some("node_modules older than pnpm-lock.yaml")
        );
    }

    #[test]
    fn each_platform_generates_its_own_sdk_resources() {
        let repo = Path::new("/repo");
        let of = |platform| SdkResources::of(repo, &platform).unwrap();
        let android = of(PlatformType::Android);
        assert_eq!(android.icon_ext, "xml");
        assert_eq!(
            android.icons,
            repo.join("lingxia-sdk/android/lingxia/src/main/res/drawable")
        );
        assert_eq!(
            android.strings,
            repo.join("lingxia-sdk/android/lingxia/src/main/res/values/strings.xml")
        );
        for apple in [PlatformType::Ios, PlatformType::MacOs] {
            let apple = of(apple);
            assert_eq!((apple.name, apple.icon_ext), ("Apple", "pdf"));
            assert_eq!(
                apple.icons,
                repo.join("lingxia-sdk/apple/Sources/Resources/icons")
            );
            assert_eq!(
                apple.strings,
                repo.join("lingxia-sdk/apple/Sources/Resources/en.lproj/Localizable.strings")
            );
        }
        let harmony = of(PlatformType::Harmony);
        assert_eq!(harmony.icon_ext, "svg");
        assert_eq!(
            harmony.icons,
            repo.join("lingxia-sdk/harmony/lingxia/src/main/resources/rawfile/icons")
        );
        assert_eq!(
            harmony.strings,
            repo.join("lingxia-sdk/harmony/lingxia/src/main/resources/base/element/string.json")
        );
        assert!(SdkResources::of(repo, &PlatformType::Windows).is_none());
    }

    /// The repository's own icons and strings, generated into a scratch SDK tree.
    #[test]
    fn sdk_resources_are_generated_when_missing_and_left_alone_when_current() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = tempfile::tempdir().unwrap();
        for (platform, locale) in [
            (PlatformType::Android, "values-zh-rCN/strings.xml"),
            (PlatformType::Ios, "zh-Hans.lproj/Localizable.strings"),
            (PlatformType::Harmony, "zh_CN/element/string.json"),
        ] {
            let real = SdkResources::of(&repo, &platform).unwrap();
            let root = out.path().join(real.name);
            let sdk = SdkResources {
                name: real.name,
                icons: root.join("icons"),
                icon_ext: real.icon_ext,
                strings: root.join(real.strings.strip_prefix(&real.strings_root).unwrap()),
                strings_root: root.clone(),
            };
            sdk.ensure(&repo).unwrap();
            assert!(sdk.strings.is_file(), "{}", sdk.strings.display());
            assert!(root.join(locale).is_file(), "{locale}");
            assert!(newest(&sdk.icons, false).is_some(), "{} icons", real.name);
            let generated = newest(&root, false).unwrap();
            sdk.ensure(&repo).unwrap();
            assert_eq!(
                newest(&root, false).unwrap(),
                generated,
                "current output is kept"
            );
            // One icon gone, with a committed file beside the generated ones: only the
            // missing output counts.
            let icon = fs::read_dir(&sdk.icons)
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            fs::remove_file(&icon).unwrap();
            write(&sdk.icons, "committed.png", "");
            assert!(sdk.icons_stale(&repo.join("design/icons/svg")));
            sdk.ensure(&repo).unwrap();
            assert!(icon.is_file(), "{}", icon.display());
        }
    }

    #[test]
    fn every_failed_install_is_reported_together() {
        let temp = tempfile::tempdir().unwrap();
        let broken = |name: &str| {
            let dir = temp.path().join(name);
            // npm refuses a manifest it cannot parse, without touching the network.
            write(&dir, "package.json", r#"{"name": "broken","#);
            dir
        };
        let (a, b) = (broken("a"), broken("b"));
        let error = format!(
            "{:#}",
            ensure_installed(&[a.clone(), b.clone()], false).unwrap_err()
        );
        assert!(
            error.starts_with("installing packages failed in 2 folders"),
            "{error}"
        );
        for dir in [&a, &b] {
            assert!(error.contains(&dir.display().to_string()), "{error}");
        }
    }

    #[test]
    fn output_is_stale_when_missing_empty_or_older_than_an_input() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let source = write(root, "pkg/src/index.ts", "");
        let inputs = [root.join("pkg")];
        let outputs = [root.join("pkg/dist")];
        assert!(stale(&inputs, &outputs), "missing");
        fs::create_dir(root.join("pkg/dist")).unwrap();
        assert!(stale(&inputs, &outputs), "empty");
        let built = write(root, "pkg/dist/index.js", "");
        age(&source, 60);
        assert!(!stale(&inputs, &outputs));
        // Tests, dependencies and dot-files are not what dist is built from.
        for ignored in ["tests/a.test.ts", "node_modules/x/index.js", ".cache"] {
            write(root, &format!("pkg/{ignored}"), "");
        }
        assert!(!stale(&inputs, &outputs));
        age(&built, 120);
        assert!(stale(&inputs, &outputs), "a source is newer than the build");
    }

    #[test]
    fn a_rebuilt_package_rebuilds_its_dependents_after_itself() {
        let member = |name: &str, deps: &[&str]| Member {
            name: name.to_string(),
            dir: PathBuf::new(),
            depends_on: deps.iter().map(|dep| dep.to_string()).collect(),
        };
        // Workspace order puts the dependent first.
        let members = [
            member("@lingxia/a-webview", &["@lingxia/logic"]),
            member("@lingxia/logic", &["typescript"]),
            member("@lingxia/test", &[]),
        ];
        assert_eq!(rebuild_order(&members, &[false, true, false]), [1, 0]);
        assert_eq!(rebuild_order(&members, &[true, false, false]), [0]);
        assert!(rebuild_order(&members, &[false, false, false]).is_empty());
    }

    /// A LingXia checkout's `packages/` with members that build `src/index.js` into `dist`.
    fn checkout(root: &Path, members: &[(&str, &[&str])]) -> PathBuf {
        let packages = root.join("packages");
        write(
            &packages,
            "package.json",
            r#"{"private":true,"workspaces":["*"]}"#,
        );
        fs::create_dir_all(root.join("lingxia-sdk")).unwrap();
        let build = "node -e \"const fs=require('fs');fs.mkdirSync('dist',{recursive:true});fs.copyFileSync('src/index.js','dist/index.js')\"";
        for (name, deps) in members {
            let deps: serde_json::Map<String, serde_json::Value> = deps
                .iter()
                .map(|dep| (dep.to_string(), "*".into()))
                .collect();
            let package = serde_json::json!({
                "name": name, "scripts": {"build": build}, "dependencies": deps,
            });
            write(
                &packages,
                &format!("{name}/package.json"),
                &package.to_string(),
            );
            write(
                &packages,
                &format!("{name}/src/index.js"),
                "export const one = 1;\n",
            );
        }
        packages
    }

    #[test]
    fn an_app_input_in_a_members_build_output_names_that_member() {
        let temp = tempfile::tempdir().unwrap();
        let packages = checkout(temp.path(), &[("logic", &[]), ("webview", &[])]);
        let elsewhere = write(temp.path(), "other/dist/index.js", "");
        let files = [
            packages.join("webview/dist/index.js"),
            packages.join("webview/dist/bridge.js"),
            // An app compiling a member's sources sees the save itself.
            packages.join("logic/src/index.js"),
            elsewhere,
        ];
        let builds = linked_builds(files.iter().map(PathBuf::as_path));
        let packages = dunce::canonicalize(&packages).unwrap();
        assert_eq!(
            builds,
            [LinkedBuild {
                packages: packages.clone(),
                name: "webview".into(),
                dir: packages.join("webview"),
                src: packages.join("webview/src"),
            }]
        );
    }

    #[test]
    fn a_saved_member_rebuilds_itself_and_its_dependents_only() {
        let temp = tempfile::tempdir().unwrap();
        let packages = checkout(
            temp.path(),
            &[("kit", &["logic"]), ("logic", &[]), ("test", &[])],
        );
        write(&packages, "logic/src/index.js", "export const one = 2;\n");
        assert_eq!(
            rebuild_member(&packages, "logic").unwrap(),
            ["logic", "kit"]
        );
        assert_eq!(
            fs::read_to_string(packages.join("logic/dist/index.js")).unwrap(),
            "export const one = 2;\n"
        );
        assert!(packages.join("kit/dist/index.js").is_file());
        assert!(
            !packages.join("test/dist").exists(),
            "an unrelated member is left alone"
        );
        // The next session start finds it current.
        let members = build_members(&packages);
        assert!(!stale(
            std::slice::from_ref(&members[1].dir),
            &[members[1].dir.join("dist").join(BUILT_STAMP)]
        ));
    }

    #[test]
    fn workspace_members_with_a_build_script_are_found_through_the_globs() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(root, "package.json", r#"{"workspaces":["*","liuli/*"]}"#);
        write(
            root,
            "logic/package.json",
            r#"{"name":"@x/logic","scripts":{"build":"tsc"}}"#,
        );
        write(
            root,
            "webview/package.json",
            r#"{"name":"@x/webview","scripts":{"build":"tsc"},"devDependencies":{"@x/logic":"*"}}"#,
        );
        write(root, "view/package.json", r#"{"name":"@x/view"}"#);
        write(
            root,
            "liuli/kit/package.json",
            r#"{"name":"@x/kit","scripts":{"build":"x"}}"#,
        );
        let members = build_members(root);
        let names: Vec<&str> = members.iter().map(|member| member.name.as_str()).collect();
        assert_eq!(names, ["@x/logic", "@x/webview", "@x/kit"]);
        assert_eq!(members[1].depends_on, ["@x/logic"]);
    }
}
