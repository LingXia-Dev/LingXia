//! A host refuses a GPU page compiled for another View contract (`VIEW_COMPAT`) on the device;
//! a build that bundles one refuses it here instead.
use crate::commands::dev::lxapp_manifest::view_requirement;
use anyhow::{Context, Result, bail};
use lingxia_control_protocol::dev_session::ViewWire;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIX: &str = "build the lxapp and the app with the same LingXia version: link @lingxia/* to \
                   the packages of the LingXia commit the app is pinned to, or pin the app to the \
                   commit those packages come from (`lingxia pin <commit>`)";

/// What a command may do to learn which crates the host builds with.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostCrates {
    /// Resolve them as the build is about to, `Cargo.lock` included.
    Resolve,
    /// Read them from `Cargo.lock` as it stands; a host that cannot be read is said, not refused.
    AsLocked,
}

/// Fails when a bundle's compiled GPU pages need another View contract than the one the host
/// at `native_dir` compiles. A host without a native crate links a prebuilt SDK whose contract
/// the CLI cannot read; it is said, not refused.
pub(super) fn ensure_host_renders(
    native_dir: &Path,
    bundles: &[&Path],
    crates: HostCrates,
) -> Result<()> {
    let needs: Vec<(String, ViewWire)> = bundles
        .iter()
        .filter_map(|dist| Some((app_id(dist), view_requirement(dist)?)))
        .collect();
    if needs.is_empty() {
        return Ok(());
    }
    if !native_dir.join("Cargo.toml").is_file() {
        eprintln!(
            "note: {} has no Cargo.toml, so the View contract of the SDK it links is not checked against its GPU lxapps",
            native_dir.display()
        );
        return Ok(());
    }
    let hosts = match host_contracts(native_dir, crates) {
        Ok(hosts) => hosts,
        Err(error) if crates == HostCrates::AsLocked => {
            eprintln!(
                "note: the View contract of {} is not checked against its GPU lxapps until it is built: {error:#}",
                native_dir.display()
            );
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    if hosts.is_empty() {
        bail!(
            "{} compiles no GPU View (no lingxia-view crate), so it cannot render {}'s GPU pages",
            native_dir.display(),
            needs[0].0
        );
    }
    for (app_id, need) in &needs {
        if let Some((host, source)) = hosts.iter().find(|(host, root)| !renders(host, root, need)) {
            bail!(
                "{app_id}: this View bundle needs View contract {need}, but the native host has {host} (lingxia-view at {}); {FIX}",
                source.display()
            );
        }
    }
    Ok(())
}

fn renders(host: &ViewWire, root: &Path, need: &ViewWire) -> bool {
    host.renders(need)
        || std::fs::read_to_string(root.join("src/engine/readers.txt"))
            .is_ok_and(|pairs| pairs.lines().any(|pair| pair == format!("{host} {need}")))
}

fn app_id(dist: &Path) -> String {
    std::fs::read(dist.join("lxapp.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|manifest| manifest["appId"].as_str().map(str::to_string))
        .unwrap_or_else(|| dist.display().to_string())
}

/// The View contract of each `lingxia-view` the host crate's build resolves, with its source: the
/// pinned checkout, a local override or the registry, as cargo itself would build it.
fn host_contracts(native_dir: &Path, crates: HostCrates) -> Result<Vec<(ViewWire, PathBuf)>> {
    let mut command = Command::new("cargo");
    command.args(["metadata", "--color", "never", "--format-version", "1"]);
    if crates == HostCrates::AsLocked {
        command.arg("--locked");
    }
    command
        .arg("--manifest-path")
        .arg(native_dir.join("Cargo.toml"))
        .current_dir(native_dir);
    crate::pin::overrides::apply(&mut command, native_dir)?;
    let output = command.output().context("run cargo metadata")?;
    if !output.status.success() && crates == HostCrates::AsLocked {
        bail!("{}", crate::lxapp::first_error(&output.stderr));
    }
    if !output.status.success() {
        bail!(
            "cargo metadata for {} failed, so its View contract is unknown: {}",
            native_dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("parse cargo metadata")?;
    let mut contracts = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        if package["name"] != "lingxia-view" {
            continue;
        }
        let Some(root) = package["manifest_path"]
            .as_str()
            .and_then(|path| Path::new(path).parent())
        else {
            continue;
        };
        contracts.push((source_contract(root)?, root.to_path_buf()));
    }
    Ok(contracts)
}

/// The contract a `lingxia-view` source compiles: its generated protocol constants.
fn source_contract(crate_root: &Path) -> Result<ViewWire> {
    let path = crate_root.join("src/protocol/generated.rs");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let constant = |name: &str| {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(&format!("pub const {name}: ")))
            .and_then(|rest| {
                rest.split_once('=').map(|(_, value)| {
                    value
                        .trim()
                        .trim_end_matches(';')
                        .trim()
                        .trim_matches('"')
                        .to_string()
                })
            })
    };
    match (
        constant("VIEW_ABI").and_then(|abi| abi.parse().ok()),
        constant("VIEW_CONTRACT"),
    ) {
        (Some(view_abi), Some(contract)) => Ok(ViewWire { view_abi, contract }),
        _ => bail!("{} names no VIEW_ABI and VIEW_CONTRACT", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host crate whose `lingxia-view` is a path dependency compiling `contract`.
    fn host(contract: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let view = dir.path().join("lingxia-view");
        std::fs::create_dir_all(view.join("src/protocol")).unwrap();
        std::fs::write(
            view.join("Cargo.toml"),
            "[package]\nname = \"lingxia-view\"\nversion = \"0.32.0\"\nedition = \"2024\"\n",
        )
        .unwrap();
        std::fs::write(view.join("src/lib.rs"), "").unwrap();
        std::fs::write(
            view.join("src/protocol/generated.rs"),
            format!("pub const VIEW_ABI: u32 = 7;\n/// The contract.\npub const VIEW_CONTRACT: &str = \"{contract}\";\n"),
        )
        .unwrap();
        let native = dir.path().join("native");
        std::fs::create_dir_all(native.join("src")).unwrap();
        std::fs::write(
            native.join("Cargo.toml"),
            "[package]\nname = \"host\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nlingxia-view = { path = \"../lingxia-view\" }\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(native.join("src/lib.rs"), "").unwrap();
        dir
    }

    /// An lxapp's build output whose GPU page was compiled for `contract`.
    fn bundle(contract: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("lxapp.json"),
            r#"{"appId":"shop","pages":[{"path":"pages/home/index.js"}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("pages/home")).unwrap();
        std::fs::write(
            dir.path().join("pages/home/index.js"),
            format!("// LingXia View module; {{\"viewAbi\":7,\"contract\":\"{contract}\",\"compiler\":\"0.32.0\",\"checkpoints\":1}}\n(function(){{}})\n"),
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_cross_abi_reader_only_admits_the_exact_published_pair() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("src/engine");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readers.txt"), "8/abcd 7/aaaa\n").unwrap();
        let wire = |view_abi, hash: &str| super::ViewWire {
            view_abi,
            contract: hash.into(),
        };
        let host = wire(8, "abcd");
        assert!(super::renders(&host, root.path(), &wire(7, "aaaa")));
        assert!(!super::renders(&host, root.path(), &wire(8, "aaaa")));
        assert!(!super::renders(&host, root.path(), &wire(7, "abcd")));
    }

    #[test]
    fn a_bundle_for_another_contract_is_refused_with_the_runtime_words_and_the_fix() {
        let host = host("1d539de62207d5a5");
        let bundle = bundle("9065d127f73a48dd");
        let native = host.path().join("native");
        let error = ensure_host_renders(&native, &[bundle.path()], HostCrates::Resolve)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with("shop: this View bundle needs View contract 7/9065d127f73a48dd, but the native host has 7/1d539de62207d5a5"),
            "{error}"
        );
        assert!(
            error.contains(
                "link @lingxia/* to the packages of the LingXia commit the app is pinned to"
            ),
            "{error}"
        );
        assert!(error.contains("`lingxia pin <commit>`"), "{error}");
        // The build above wrote the lock file `check` reads.
        let checked =
            ensure_host_renders(&native, &[bundle.path()], HostCrates::AsLocked).unwrap_err();
        assert_eq!(checked.to_string(), error);
    }

    #[test]
    fn a_check_leaves_the_lock_file_to_the_build() {
        let host = host("1d539de62207d5a5");
        let bundle = bundle("9065d127f73a48dd");
        let native = host.path().join("native");
        let lock = native.join("Cargo.lock");
        let check = || ensure_host_renders(&native, &[bundle.path()], HostCrates::AsLocked);
        // Never built: nothing to read, so nothing is refused and nothing is written.
        check().unwrap();
        assert!(!lock.exists());

        // Locked for another version of the host: the same.
        host_contracts(&native, HostCrates::Resolve).unwrap();
        let manifest = std::fs::read_to_string(native.join("Cargo.toml")).unwrap();
        std::fs::write(
            native.join("Cargo.toml"),
            manifest.replace("0.1.0", "0.2.0"),
        )
        .unwrap();
        let before = std::fs::read(&lock).unwrap();
        check().unwrap();
        assert_eq!(std::fs::read(&lock).unwrap(), before);
    }

    #[test]
    fn a_bundle_for_the_host_contract_passes() {
        let host = host("1d539de62207d5a5");
        let bundle = bundle("1d539de62207d5a5");
        ensure_host_renders(
            &host.path().join("native"),
            &[bundle.path()],
            HostCrates::Resolve,
        )
        .unwrap();
    }
}
