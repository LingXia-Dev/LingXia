//! Native extensions: the manifest a route crate declares in its `Cargo.toml`, and the Cargo
//! metadata that carries it to the host crate's build script.

use anyhow::{Context, Result, bail};

/// `DEP_<LINKS>_<KEY>`: the keys an extension's build script publishes to its dependents.
const ID_KEY: &str = "LINGXIA_EXTENSION_ID";
const VERSION_KEY: &str = "LINGXIA_EXTENSION_VERSION";
const LIB_KEY: &str = "LINGXIA_EXTENSION_LIB";
const PACKAGE_KEY: &str = "LINGXIA_EXTENSION_PACKAGE";

/// `[package.metadata.lingxia.extension]` and what Cargo says about the same crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionManifest {
    /// Reverse-DNS, lowercase: the registry privilege class, the `nativeExtensions` key and
    /// the crate's Cargo `links`.
    pub id: String,
    /// The crate's lib name, how a dependent names it unless it renames the dependency.
    pub lib: String,
    pub package: String,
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
    if let Some(key) = manifest.keys().find(|key| key.as_str() != "id") {
        bail!("[package.metadata.lingxia.extension] has an unknown key `{key}`");
    }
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

/// The `cargo::metadata` lines an extension's build script prints for its dependents.
pub(crate) fn metadata_lines(manifest: &ExtensionManifest, version: &str) -> Vec<String> {
    [
        (ID_KEY, manifest.id.as_str()),
        (VERSION_KEY, version),
        (LIB_KEY, manifest.lib.as_str()),
        (PACKAGE_KEY, manifest.package.as_str()),
    ]
    .into_iter()
    .map(|(key, value)| format!("cargo::metadata={}={value}", key.to_ascii_lowercase()))
    .collect()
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
    fn ids_are_lowercase_reverse_dns() {
        for bad in [
            "scanner",
            "com.Foo.scanner",
            "com.foo_bar.scanner",
            "com..scanner",
            "com.1foo",
            "com.foo.",
        ] {
            let text = format!(
                "links = \"{bad}\"\n[package.metadata.lingxia.extension]\nid = \"{bad}\"\n"
            );
            let err = manifest(&text).unwrap_err().to_string();
            assert!(err.contains("reverse-DNS"), "{bad}: {err}");
        }
        let ok = "links = \"io.lab-7.scan2\"\n\
                  [package.metadata.lingxia.extension]\nid = \"io.lab-7.scan2\"\n";
        assert!(manifest(ok).unwrap().is_some());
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

    #[test]
    fn metadata_carries_id_version_and_names() {
        let ext = ExtensionManifest {
            id: "com.foo.scanner".into(),
            lib: "foo_scanner".into(),
            package: "foo-scanner".into(),
        };
        assert_eq!(
            metadata_lines(&ext, "1.2.0"),
            [
                "cargo::metadata=lingxia_extension_id=com.foo.scanner",
                "cargo::metadata=lingxia_extension_version=1.2.0",
                "cargo::metadata=lingxia_extension_lib=foo_scanner",
                "cargo::metadata=lingxia_extension_package=foo-scanner",
            ]
        );
    }
}
