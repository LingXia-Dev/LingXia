//! Native extensions: the manifest a route crate declares in its `Cargo.toml`, and the Cargo
//! metadata that carries it to the host crate's build script.

use anyhow::{Context, Result, bail};

/// `DEP_<LINKS>_<KEY>`: the keys an extension's build script publishes to its dependents.
const ID_KEY: &str = "LINGXIA_EXTENSION_ID";
const VERSION_KEY: &str = "LINGXIA_EXTENSION_VERSION";
const LIB_KEY: &str = "LINGXIA_EXTENSION_LIB";
const PACKAGE_KEY: &str = "LINGXIA_EXTENSION_PACKAGE";
/// Its route names, comma-separated, so the host's build script finds two that collide.
const ROUTES_KEY: &str = "LINGXIA_EXTENSION_ROUTES";
/// Its `access`; absent from one built before it was published.
const ACCESS_KEY: &str = "LINGXIA_EXTENSION_ACCESS";

/// Where a host names the lxapps that may call an extension whose `access` is `"host"`.
const APPS_TABLE: &str = "[package.metadata.lingxia.extension-apps]";

/// `[package.metadata.lingxia.extension]` and what Cargo says about the same crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionManifest {
    /// Reverse-DNS, lowercase: the registry privilege class, the `nativeExtensions` key and
    /// the crate's Cargo `links`.
    pub id: String,
    /// The crate's lib name, how a dependent names it unless it renames the dependency.
    pub lib: String,
    pub package: String,
    pub access: Access,
}

/// `access` in `[package.metadata.lingxia.extension]`: which lxapps hold the extension's
/// privilege class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// The registry privilege model: allowed unless an app's registry grant leaves it out.
    #[default]
    Default,
    /// `access = "granted"`: only home, and an app whose registry grant's allowlist names the id.
    Granted,
    /// `access = "host"`: only the lxapps the host's `Cargo.toml` names, home included.
    Host,
}

impl Access {
    /// As `Cargo.toml` spells it.
    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Granted => "granted",
            Self::Host => "host",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        [Self::Default, Self::Granted, Self::Host]
            .into_iter()
            .find(|access| access.name() == name)
    }

    /// The `lingxia::host::ExtensionAccess` variant.
    pub(crate) fn variant(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Granted => "Granted",
            Self::Host => "Host",
        }
    }
}

/// The namespace every route of extension `id` lives under: its last label, so the route
/// `scanner.scan` is `com.foo.scanner`'s.
pub fn route_namespace(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// The extension manifest in a crate's `Cargo.toml`; `None` when it declares none. Fails when
/// the manifest is malformed or the crate's `links` is not its id.
pub fn read_manifest(cargo_toml: &str) -> Result<Option<ExtensionManifest>> {
    let table: toml::Table = toml::from_str(cargo_toml).context("parse Cargo.toml")?;
    let package = table.get("package").and_then(toml::Value::as_table);
    let Some(manifest) = package
        .and_then(|package| package.get("metadata"))
        .and_then(|metadata| metadata.get("lingxia"))
        .and_then(|lingxia| lingxia.get("extension"))
    else {
        return Ok(None);
    };
    let Some(manifest) = manifest.as_table() else {
        bail!("[package.metadata.lingxia.extension] must be a table");
    };
    if let Some(key) = manifest
        .keys()
        .find(|key| !matches!(key.as_str(), "id" | "access"))
    {
        bail!("[package.metadata.lingxia.extension] has an unknown key `{key}`");
    }
    let access = match manifest.get("access") {
        None => Access::Default,
        Some(access) => access.as_str().and_then(Access::parse).with_context(|| {
            "[package.metadata.lingxia.extension] `access` is \"default\", \"granted\" (only \
             home and apps whose registry grant names the id) or \"host\" (only the apps the \
             host names)"
        })?,
    };
    let Some(id) = manifest.get("id").and_then(toml::Value::as_str) else {
        bail!(
            "[package.metadata.lingxia.extension] needs `id`, e.g. `id = \"com.example.scanner\"`"
        );
    };
    if !is_valid_id(id) {
        bail!(
            "extension id `{id}` must be reverse-DNS: two or more dot-separated labels of \
             lowercase letters, digits and `-`, each starting with a letter"
        );
    }
    let field = |key: &str| {
        package
            .and_then(|p| p.get(key))
            .and_then(toml::Value::as_str)
    };
    if field("links") != Some(id) {
        bail!(
            "native extension `{id}` must set `links = \"{id}\"` under [package], so Cargo \
             refuses a second crate claiming this id"
        );
    }
    let package = field("name").context("[package] has no name")?.to_string();
    let lib = table
        .get("lib")
        .and_then(|lib| lib.get("name"))
        .and_then(toml::Value::as_str)
        .map_or_else(|| package.replace('-', "_"), str::to_string);
    Ok(Some(ExtensionManifest {
        id: id.to_string(),
        lib,
        package,
        access,
    }))
}

/// Labels of `[a-z][a-z0-9-]*`: no `_`, so two ids never map to one `DEP_*` prefix.
fn is_valid_id(id: &str) -> bool {
    let labels: Vec<&str> = id.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            label.starts_with(|c: char| c.is_ascii_lowercase())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// A `nativeExtensions` entry's `major.minor` (a patch is allowed and never gates), refused as
/// the runtime refuses it: an id that is no extension's, or a line that is no version.
pub fn requirement(id: &str, line: &str) -> Result<(u32, u32)> {
    if !is_valid_id(id) {
        bail!(
            "`{id}` is no native extension id: two or more dot-separated labels of [a-z][a-z0-9-]*"
        );
    }
    let mut parts = line.trim().split('.').map(str::parse::<u32>);
    let numbers = (parts.next(), parts.next(), parts.next(), parts.next());
    match numbers {
        (Some(Ok(major)), Some(Ok(minor)), None | Some(Ok(_)), None) => Ok((major, minor)),
        _ => bail!("`{id}` needs {line:?}, which is not `major.minor`"),
    }
}

/// One `nativeExtensions` entry, parsed as the runtime parses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub line: (u32, u32),
    /// The host classes (`mobile`, `desktop`) that must link it; `None` for every host.
    pub on: Option<Vec<String>>,
}

impl Requirement {
    /// Whether a host on `platform` (`android`, `ios`, `harmony`, `macos`, `windows`) must
    /// link it; a platform of no known class is bound.
    pub fn binds(&self, platform: &str) -> bool {
        match (&self.on, host_class(platform)) {
            (Some(on), Some(class)) => on.iter().any(|listed| listed == class),
            _ => true,
        }
    }
}

/// `"major.minor"`, or `{ "version": "major.minor", "on": ["mobile" | "desktop", ...] }`.
pub fn requirement_entry(id: &str, entry: &serde_json::Value) -> Result<Requirement> {
    let (line, on) = match entry {
        serde_json::Value::String(line) => (line.as_str(), None),
        serde_json::Value::Object(fields) => {
            if let Some(unknown) = fields
                .keys()
                .find(|key| !matches!(key.as_str(), "version" | "on"))
            {
                bail!("`{id}` has `{unknown}`; an entry takes only `version` and `on`");
            }
            let line = fields
                .get("version")
                .and_then(|line| line.as_str())
                .ok_or_else(|| anyhow::anyhow!("`{id}` needs `version` as \"major.minor\""))?;
            let on = fields
                .get("on")
                .and_then(|on| on.as_array())
                .map(|on| {
                    on.iter()
                        .map(|class| match class.as_str() {
                            Some(class @ ("mobile" | "desktop")) => Ok(class.to_string()),
                            _ => bail!("`{id}` `on` lists {class}; a host class is \"mobile\" or \"desktop\""),
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .transpose()?
                .filter(|on| !on.is_empty())
                .ok_or_else(|| {
                    anyhow::anyhow!("`{id}` needs `on` naming at least one of \"mobile\" and \"desktop\"")
                })?;
            (line, Some(on))
        }
        _ => bail!("`{id}` needs \"major.minor\" or {{ \"version\", \"on\" }}"),
    };
    Ok(Requirement {
        line: requirement(id, line)?,
        on,
    })
}

/// The host class a platform's builds report: phones and tablets are `mobile`.
pub fn host_class(platform: &str) -> Option<&'static str> {
    match platform {
        "android" | "ios" | "harmony" => Some("mobile"),
        "macos" | "windows" => Some("desktop"),
        _ => None,
    }
}

/// Whether linked `version` meets `major.minor`: the same major at that minor or later; under
/// 0, where every minor may break, that minor exactly. As the runtime reads it, only a plain
/// `major.minor.patch` meets anything, so a pre-release never does.
pub fn meets(version: &str, (major, minor): (u32, u32)) -> bool {
    let parts: Vec<_> = version.split('.').map(str::parse::<u32>).collect();
    match parts[..] {
        [Ok(have_major), Ok(have_minor), Ok(_)] if have_major == major => {
            if major == 0 {
                have_minor == minor
            } else {
                have_minor >= minor
            }
        }
        _ => false,
    }
}

/// The `cargo::metadata` lines an extension's build script prints for its dependents.
pub(crate) fn metadata_lines(
    manifest: &ExtensionManifest,
    version: &str,
    routes: &[String],
) -> Vec<String> {
    let routes = routes.join(",");
    [
        (ID_KEY, manifest.id.as_str()),
        (VERSION_KEY, version),
        (LIB_KEY, manifest.lib.as_str()),
        (PACKAGE_KEY, manifest.package.as_str()),
        (ROUTES_KEY, routes.as_str()),
        (ACCESS_KEY, manifest.access.name()),
    ]
    .into_iter()
    .map(|(key, value)| format!("cargo::metadata={}={value}", key.to_ascii_lowercase()))
    .collect()
}

/// An extension the host crate links, from its build-script metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkedExtension {
    pub(crate) id: String,
    pub(crate) version: String,
    /// The name the host crate reaches it by: its lib name, or the host's rename.
    pub(crate) krate: String,
    pub(crate) routes: Vec<String>,
    pub(crate) access: Access,
    /// The lxapps the host names for it; only under [`Access::Host`].
    pub(crate) apps: Vec<String>,
}

/// The extensions among a crate's direct dependencies, by id: Cargo passes an extension's
/// metadata to its direct dependents' build scripts only. `cargo_toml` is the dependent's,
/// for its renames.
pub(crate) fn linked_extensions(
    vars: impl IntoIterator<Item = (String, String)>,
    cargo_toml: &str,
    workspace_toml: Option<&str>,
) -> Result<Vec<LinkedExtension>> {
    let vars: std::collections::HashMap<String, String> = vars.into_iter().collect();
    let renames = dependency_renames(cargo_toml, workspace_toml)?;
    let mut linked = Vec::new();
    for (key, id) in &vars {
        let Some(prefix) = key
            .strip_prefix("DEP_")
            .and_then(|key| key.strip_suffix(&format!("_{ID_KEY}")))
        else {
            continue;
        };
        let field = |name: &str| {
            vars.get(&format!("DEP_{prefix}_{name}"))
                .cloned()
                .with_context(|| format!("extension `{id}` published no {name}"))
        };
        let package = field(PACKAGE_KEY)?;
        let krate = match renames.iter().find(|(_, renamed)| *renamed == package) {
            Some((key, _)) => key.replace('-', "_"),
            None => field(LIB_KEY)?,
        };
        let routes = field(ROUTES_KEY)?
            .split(',')
            .filter(|route| !route.is_empty())
            .map(str::to_string)
            .collect();
        let access = match vars.get(&format!("DEP_{prefix}_{ACCESS_KEY}")) {
            None => Access::Default,
            Some(name) => Access::parse(name).with_context(|| {
                format!(
                    "extension `{id}` has access \"{name}\", which this \
                     lingxia-native-codegen does not know; update it"
                )
            })?,
        };
        linked.push(LinkedExtension {
            id: id.clone(),
            version: field(VERSION_KEY)?,
            krate,
            routes,
            access,
            apps: Vec::new(),
        });
    }
    linked.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(linked)
}

/// `(key, package)` for every dependency the manifest renames with `package = "…"`, directly or
/// through `workspace = true` and the workspace's `[workspace.dependencies]`.
fn dependency_renames(
    cargo_toml: &str,
    workspace_toml: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let table: toml::Table = toml::from_str(cargo_toml).context("parse Cargo.toml")?;
    let workspace: Option<toml::Table> = workspace_toml
        .map(toml::from_str)
        .transpose()
        .context("parse the workspace Cargo.toml")?;
    let inherited = workspace
        .as_ref()
        .and_then(|root| root.get("workspace")?.get("dependencies")?.as_table());
    let targets = table
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|targets| targets.values());
    let tables = table
        .get("dependencies")
        .into_iter()
        .chain(targets.filter_map(|target| target.get("dependencies")))
        .filter_map(toml::Value::as_table);
    Ok(tables
        .flatten()
        .filter_map(|(key, dep)| {
            let package = match dep.get("package") {
                Some(package) => package,
                None if dep.get("workspace")?.as_bool()? => inherited?.get(key)?.get("package")?,
                None => return None,
            };
            Some((key.clone(), package.as_str()?.to_string()))
        })
        .collect())
}

/// Gives each linked extension the lxapps the host's `Cargo.toml` names for it. An extension
/// with `access = "host"` must be named, `[]` for nobody; one of another access must not, since
/// the list would restrict nothing. An id the host does not link here is left alone: it may link
/// on another platform.
fn name_apps(linked: &mut [LinkedExtension], cargo_toml: &str) -> Result<()> {
    let table: toml::Table = toml::from_str(cargo_toml).context("parse Cargo.toml")?;
    let named = table
        .get("package")
        .and_then(|package| package.get("metadata"))
        .and_then(|metadata| metadata.get("lingxia"))
        .and_then(|lingxia| lingxia.get("extension-apps"));
    let named = match named {
        None => None,
        Some(named) => Some(
            named
                .as_table()
                .with_context(|| format!("{APPS_TABLE} must be a table"))?,
        ),
    };
    for ext in linked {
        let id = &ext.id;
        let apps = named.and_then(|named| named.get(id));
        if ext.access != Access::Host {
            if apps.is_some() {
                bail!(
                    "{APPS_TABLE} names lxapps for `{id}`, whose access is \"{}\": the list \
                     would keep nobody out; remove it",
                    ext.access.name()
                );
            }
            continue;
        }
        let apps = apps.with_context(|| {
            format!(
                "native extension `{id}` may be called only by the lxapps this host names. Add \
                 to its Cargo.toml:\n\n{APPS_TABLE}\n\"{id}\" = [\"<appId>\"]\n\nor `[]` for \
                 nobody"
            )
        })?;
        ext.apps = apps
            .as_array()
            .and_then(|apps| {
                apps.iter()
                    .map(|app| {
                        app.as_str()
                            .filter(|app| !app.is_empty() && !app.contains(char::is_whitespace))
                            .map(str::to_string)
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .with_context(|| format!("{APPS_TABLE} `{id}` must be a list of appIds"))?;
    }
    Ok(())
}

/// `mod __lingxia_extensions`: `install()` installs every linked extension's routes and
/// `LINKED` is their `(id, version)` table, plus the crate's own if it is extension `own`.
/// The install chain a crate's registry ends with: a host crate (`links`) installs the
/// extensions among its direct dependencies; a `routes!()` crate links none, so an extension
/// reached through another is never linked. A host fails when two of them, or one and the
/// host's `own_routes`, define one route.
pub(crate) fn install_chain(
    links: bool,
    vars: impl IntoIterator<Item = (String, String)>,
    cargo_toml: &str,
    workspace_toml: Option<&str>,
    own: Option<(&str, &str)>,
    own_routes: &[String],
) -> Result<String> {
    let mut linked = Vec::new();
    if links {
        linked = linked_extensions(vars, cargo_toml, workspace_toml)?;
        refuse_route_collisions(&linked, own_routes)?;
        name_apps(&mut linked, cargo_toml)?;
    }
    Ok(render_chain(&linked, own))
}

/// The runtime refuses a route registered twice when the host starts; this names the two
/// owners at build time instead.
fn refuse_route_collisions(linked: &[LinkedExtension], own_routes: &[String]) -> Result<()> {
    let mut owners: std::collections::HashMap<&str, String> = own_routes
        .iter()
        .map(|route| (route.as_str(), "this crate".to_string()))
        .collect();
    for ext in linked {
        let owner = format!("native extension `{}` (crate `{}`)", ext.id, ext.krate);
        for route in &ext.routes {
            if let Some(first) = owners.insert(route, owner.clone()) {
                bail!(
                    "route `{route}` is defined by both {first} and {owner}; a host links one \
                     of two extensions whose ids end in the same label, and its own routes stay \
                     out of an extension's namespace"
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn render_chain(linked: &[LinkedExtension], own: Option<(&str, &str)>) -> String {
    let mut out = String::from(
        "#[doc(hidden)]\n#[allow(dead_code)]\nmod __lingxia_extensions {\n    pub fn install() {\n",
    );
    for ext in linked {
        out.push_str(&format!(
            "        ::{}::__lingxia_install_routes();\n",
            ext.krate
        ));
        if ext.access == Access::Host {
            out.push_str(&format!(
                "        ::lingxia::host::name_extension_apps({:?}, &{:?});\n",
                ext.id, ext.apps
            ));
        }
    }
    out.push_str("    }\n    pub const LINKED: &[(&str, &str)] = &[\n");
    let entries = linked
        .iter()
        .map(|ext| (ext.id.as_str(), ext.version.as_str()))
        .chain(own);
    for (id, version) in entries {
        out.push_str(&format!("        ({id:?}, {version:?}),\n"));
    }
    out.push_str("    ];\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(extra: &str) -> Result<Option<ExtensionManifest>> {
        read_manifest(&format!(
            "[package]\nname = \"foo-scanner\"\nversion = \"1.2.0\"\n{extra}"
        ))
    }

    #[test]
    fn a_crate_without_the_table_is_no_extension() {
        assert_eq!(manifest("").unwrap(), None);
        assert_eq!(
            manifest("[package.metadata.lingxia]\nother = 1\n").unwrap(),
            None
        );
    }

    #[test]
    fn an_extension_names_its_lib_by_package_or_lib_table() {
        let declared = "links = \"com.foo.scanner\"\n\
                        [package.metadata.lingxia.extension]\nid = \"com.foo.scanner\"\n";
        let ext = manifest(declared).unwrap().unwrap();
        assert_eq!(ext.id, "com.foo.scanner");
        assert_eq!(ext.lib, "foo_scanner");
        assert_eq!(ext.package, "foo-scanner");
        let renamed = manifest(&format!("{declared}[lib]\nname = \"scanner\"\n"))
            .unwrap()
            .unwrap();
        assert_eq!(renamed.lib, "scanner");
    }

    #[test]
    fn links_must_be_the_id() {
        let table = "[package.metadata.lingxia.extension]\nid = \"com.foo.scanner\"\n";
        for links in ["", "links = \"com.foo.other\"\n"] {
            let err = manifest(&format!("{links}{table}"))
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("links = \"com.foo.scanner\""),
                "names the fix: {err}"
            );
        }
    }

    #[test]
    fn a_manifest_id_that_is_not_reverse_dns_is_refused() {
        let text = "links = \"com.Foo.scanner\"\n\
                    [package.metadata.lingxia.extension]\nid = \"com.Foo.scanner\"\n";
        let err = manifest(text).unwrap_err().to_string();
        assert!(err.contains("reverse-DNS"), "{err}");
    }

    #[test]
    fn unknown_and_missing_keys_fail() {
        let unknown = manifest(
            "links = \"com.foo.scanner\"\n[package.metadata.lingxia.extension]\n\
             id = \"com.foo.scanner\"\nlingxia = \"0.32\"\n",
        )
        .unwrap_err();
        assert!(unknown.to_string().contains("unknown key `lingxia`"));
        let missing = manifest("[package.metadata.lingxia.extension]\n").unwrap_err();
        assert!(missing.to_string().contains("needs `id`"));
    }

    /// What one extension's build script prints, as its dependent's build script sees it.
    fn published(manifest: &ExtensionManifest, version: &str) -> Vec<(String, String)> {
        published_with_routes(manifest, version, &[])
    }

    fn published_with_routes(
        manifest: &ExtensionManifest,
        version: &str,
        routes: &[&str],
    ) -> Vec<(String, String)> {
        let links = manifest.id.to_ascii_uppercase().replace('-', "_");
        let routes: Vec<String> = routes.iter().map(|route| route.to_string()).collect();
        metadata_lines(manifest, version, &routes)
            .into_iter()
            .map(|line| {
                let (key, value) = line
                    .strip_prefix("cargo::metadata=")
                    .and_then(|kv| kv.split_once('='))
                    .unwrap();
                (
                    format!("DEP_{links}_{}", key.to_ascii_uppercase()),
                    value.into(),
                )
            })
            .collect()
    }

    fn extension(id: &str, package: &str) -> ExtensionManifest {
        ExtensionManifest {
            id: id.into(),
            lib: package.replace('-', "_"),
            package: package.into(),
            access: Access::Default,
        }
    }

    #[test]
    fn a_host_finds_its_extensions_by_id_through_renames() {
        let mut vars = published(&extension("com.foo.scanner", "foo-scanner"), "1.2.0");
        vars.extend(published(&extension("com.bar.pay", "bar-pay"), "0.4.1"));
        vars.push(("DEP_Z_ROOT".into(), "/z".into()));
        vars.push(("CARGO_PKG_NAME".into(), "host".into()));
        let host = "[package]\nname = \"host\"\n\
                    [target.'cfg(unix)'.dependencies]\n\
                    scan = { package = \"foo-scanner\", path = \"../s\" }\n";
        let linked = linked_extensions(vars, host, None).unwrap();
        assert_eq!(
            linked,
            [
                LinkedExtension {
                    id: "com.bar.pay".into(),
                    version: "0.4.1".into(),
                    krate: "bar_pay".into(),
                    routes: Vec::new(),
                    access: Access::Default,
                    apps: Vec::new(),
                },
                LinkedExtension {
                    id: "com.foo.scanner".into(),
                    version: "1.2.0".into(),
                    krate: "scan".into(),
                    routes: Vec::new(),
                    access: Access::Default,
                    apps: Vec::new(),
                },
            ]
        );
    }

    #[test]
    fn only_a_host_crate_links_the_extensions_it_depends_on() {
        let vars = published(&extension("com.bar.pay", "bar-pay"), "0.4.1");
        let depends = "[package]\nname = \"a\"\n[dependencies]\nbar-pay = \"0.4\"\n";
        let own = Some(("com.foo.a", "1.0.0"));
        let routes_crate = install_chain(false, vars.clone(), depends, None, own, &[]).unwrap();
        assert_eq!(routes_crate, render_chain(&[], own));
        let host = install_chain(true, vars, depends, None, None, &[]).unwrap();
        assert!(
            host.contains("::bar_pay::__lingxia_install_routes();"),
            "{host}"
        );
    }

    #[test]
    fn a_rename_inherited_from_the_workspace_is_followed() {
        let vars = published(&extension("com.foo.scanner", "foo-scanner"), "1.2.0");
        let host = "[package]\nname = \"host\"\n[dependencies]\nscan = { workspace = true }\n";
        let root = "[workspace]\nmembers = [\"host\"]\n\
                    [workspace.dependencies]\n\
                    scan = { package = \"foo-scanner\", path = \"s\" }\n";
        let linked = linked_extensions(vars, host, Some(root)).unwrap();
        assert_eq!(linked[0].krate, "scan");
    }

    #[test]
    fn a_refused_requirement_names_what_is_wrong() {
        let err = requirement("com.Foo.scanner", "1.2")
            .unwrap_err()
            .to_string();
        assert!(err.contains("com.Foo.scanner"), "{err}");
        let err = requirement("com.foo.scanner", "1.2.beta")
            .unwrap_err()
            .to_string();
        assert!(err.contains("1.2.beta"), "{err}");
    }

    /// The rule the runtime's `lxapp.json` validation shares, row by row.
    #[test]
    fn the_shared_requirement_table_holds() {
        let table: serde_json::Value = serde_json::from_str(include_str!(
            "../../../contracts/native-extensions/requirements.json"
        ))
        .unwrap();
        let rows = |path: &str| table.pointer(path).unwrap().as_array().unwrap().clone();
        for id in rows("/ids/valid") {
            let id = id.as_str().unwrap();
            assert!(requirement(id, "1.0").is_ok(), "{id:?}");
        }
        for id in rows("/ids/invalid") {
            let id = id.as_str().unwrap();
            assert!(requirement(id, "1.0").is_err(), "{id:?}");
        }
        for row in rows("/lines/valid") {
            let line = row[0].as_str().unwrap();
            let expected = (
                row[1].as_u64().unwrap() as u32,
                row[2].as_u64().unwrap() as u32,
            );
            assert_eq!(
                requirement("com.foo.x", line).unwrap(),
                expected,
                "{line:?}"
            );
        }
        for line in rows("/lines/invalid") {
            let line = line.as_str().unwrap();
            assert!(requirement("com.foo.x", line).is_err(), "{line:?}");
        }
        for row in rows("/meets") {
            let (linked, line) = (row[0].as_str().unwrap(), row[1].as_str().unwrap());
            let line_met = meets(linked, requirement("com.foo.x", line).unwrap());
            assert_eq!(line_met, row[2].as_bool().unwrap(), "{linked} for {line}");
        }
    }

    #[test]
    fn an_entry_on_some_host_classes_binds_only_their_platforms() {
        let entry = |value: serde_json::Value| requirement_entry("com.foo.indexer", &value);
        let plain = entry(serde_json::json!("1.2")).unwrap();
        assert_eq!((plain.line, plain.on.clone()), ((1, 2), None));
        assert!(
            ["android", "ios", "harmony", "macos", "windows"]
                .iter()
                .all(|p| plain.binds(p))
        );

        let desktop = entry(serde_json::json!({ "version": "1.2", "on": ["desktop"] })).unwrap();
        assert!(desktop.binds("macos") && desktop.binds("windows"));
        assert!(!desktop.binds("android") && !desktop.binds("ios") && !desktop.binds("harmony"));

        for (value, named) in [
            (serde_json::json!({ "version": "1.2", "on": [] }), "`on`"),
            (serde_json::json!({ "version": "1.2" }), "`on`"),
            (
                serde_json::json!({ "version": "1.2", "on": ["tv"] }),
                "\"tv\"",
            ),
            (serde_json::json!({ "on": ["mobile"] }), "`version`"),
            (
                serde_json::json!({ "version": "1.2", "on": ["mobile"], "platforms": [] }),
                "`platforms`",
            ),
            (
                serde_json::json!({ "version": "1.x", "on": ["mobile"] }),
                "1.x",
            ),
            (serde_json::json!(12), "major.minor"),
        ] {
            let err = entry(value).unwrap_err().to_string();
            assert!(err.contains(named), "{err}");
        }
    }

    #[test]
    fn an_extension_without_routes_still_publishes_them_empty() {
        // Cargo forwards an empty `cargo::metadata` value as an empty `DEP_*` variable.
        let vars = published(&extension("com.foo.quiet", "foo-quiet"), "1.0.0");
        assert!(vars.contains(&(
            "DEP_COM.FOO.QUIET_LINGXIA_EXTENSION_ROUTES".into(),
            String::new()
        )));
        let linked = linked_extensions(vars, "[package]\nname = \"h\"\n", None).unwrap();
        assert_eq!(linked[0].routes, Vec::<String>::new());
    }

    #[test]
    fn a_partial_publication_names_the_extension() {
        for key in ["_VERSION", "_ROUTES"] {
            let mut vars = published(&extension("com.foo.scanner", "foo-scanner"), "1.2.0");
            vars.retain(|(name, _)| !name.ends_with(key));
            let err = linked_extensions(vars, "[package]\nname = \"h\"\n", None).unwrap_err();
            assert!(
                err.to_string().contains("com.foo.scanner") && err.to_string().contains(&key[1..]),
                "{key}: {err}"
            );
        }
    }

    #[test]
    fn access_is_default_granted_or_host() {
        let declared = |access: &str| {
            manifest(&format!(
                "links = \"com.foo.pay\"\n[package.metadata.lingxia.extension]\n\
                 id = \"com.foo.pay\"\n{access}"
            ))
        };
        assert_eq!(declared("").unwrap().unwrap().access, Access::Default);
        assert_eq!(
            declared("access = \"granted\"\n").unwrap().unwrap().access,
            Access::Granted
        );
        assert_eq!(
            declared("access = \"host\"\n").unwrap().unwrap().access,
            Access::Host
        );
        for wrong in ["\"deny\"", "true"] {
            let err = declared(&format!("access = {wrong}\n"))
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("\"granted\"") && err.contains("\"host\""),
                "{err}"
            );
        }
    }

    #[test]
    fn a_host_names_the_lxapps_of_an_extension_that_asks_for_it() {
        let run = ExtensionManifest {
            access: Access::Host,
            ..extension("com.foo.run", "foo-run")
        };
        let mut vars = published(&run, "1.0.0");
        vars.extend(published(&extension("com.bar.pay", "bar-pay"), "0.4.1"));
        let chain = |names: &str| {
            let host = format!("[package]\nname = \"host\"\n{names}");
            install_chain(true, vars.clone(), &host, None, None, &[]).map_err(|e| e.to_string())
        };
        let apps = |list: &str| chain(&format!("{APPS_TABLE}\n{list}\n"));

        let named = apps("\"com.foo.run\" = [\"agent\", \"com.b.agent\"]\n\"com.not.here\" = []");
        assert!(
            named.as_ref().unwrap().contains(
                "::lingxia::host::name_extension_apps(\"com.foo.run\", &[\"agent\", \"com.b.agent\"]);"
            ),
            "{named:?}"
        );
        assert!(
            !named
                .unwrap()
                .contains("name_extension_apps(\"com.bar.pay\"")
        );
        assert!(
            apps("\"com.foo.run\" = []")
                .unwrap()
                .contains("name_extension_apps(\"com.foo.run\", &[]);")
        );

        for (what, refused, says) in [
            ("no table", chain(""), "\"com.foo.run\" = [\"<appId>\"]"),
            ("not named", apps(""), "\"com.foo.run\" = [\"<appId>\"]"),
            (
                "no list",
                apps("\"com.foo.run\" = \"agent\""),
                "a list of appIds",
            ),
            (
                "an empty appId",
                apps("\"com.foo.run\" = [\"\"]"),
                "a list of appIds",
            ),
            (
                "one that is open to all",
                apps("\"com.foo.run\" = []\n\"com.bar.pay\" = [\"agent\"]"),
                "would keep nobody out",
            ),
        ] {
            let err = refused.unwrap_err();
            assert!(err.contains(says), "{what}: {err}");
        }
    }

    #[test]
    fn an_extension_that_publishes_no_access_has_the_default_one() {
        let mut vars = published(&extension("com.foo.scanner", "foo-scanner"), "1.2.0");
        vars.retain(|(name, _)| !name.ends_with(ACCESS_KEY));
        let host = "[package]\nname = \"host\"\n";
        let linked = linked_extensions(vars.clone(), host, None).unwrap();
        assert_eq!(linked[0].access, Access::Default);
        // One from a newer LingXia is refused rather than opened to everyone.
        vars.push((
            "DEP_COM.FOO.SCANNER_LINGXIA_EXTENSION_ACCESS".into(),
            "newer".into(),
        ));
        let err = linked_extensions(vars, host, None).unwrap_err().to_string();
        assert!(err.contains("\"newer\""), "{err}");
    }

    #[test]
    fn a_route_two_linked_crates_define_names_both() {
        let mut vars = published_with_routes(
            &extension("com.a.scanner", "a-scanner"),
            "1.0.0",
            &["scanner.scan", "scanner.stop"],
        );
        vars.extend(published_with_routes(
            &extension("com.b.scanner", "b-scanner"),
            "1.0.0",
            &["scanner.scan"],
        ));
        let host = "[package]\nname = \"host\"\n";
        let err = install_chain(true, vars.clone(), host, None, None, &[])
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("`scanner.scan`")
                && err.contains("`com.a.scanner`")
                && err.contains("`com.b.scanner`"),
            "{err}"
        );

        let one = published_with_routes(
            &extension("com.a.scanner", "a-scanner"),
            "1.0.0",
            &["scanner.scan"],
        );
        let own = ["scanner.scan".to_string()];
        let err = install_chain(true, one.clone(), host, None, None, &own)
            .unwrap_err()
            .to_string();
        assert!(err.contains("this crate"), "{err}");
        assert!(install_chain(true, one, host, None, None, &[]).is_ok());
    }

    #[test]
    fn an_extensions_namespace_is_its_ids_last_label() {
        assert_eq!(route_namespace("com.foo.scanner"), "scanner");
        assert_eq!(route_namespace("io.lab-7.bar-pay"), "bar-pay");
    }
}
