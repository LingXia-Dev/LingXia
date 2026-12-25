//! Pre-flight artifact identity check.
//!
//! Extracts the real bundle/package identity from the built artifact and
//! compares it with the identity the store expects BEFORE any credential
//! resolution or network request, so a wrong-app artifact fails immediately
//! with a repackage hint. Formats whose
//! identity cannot be read offline are skipped with an explicit note, never
//! silently.

use anyhow::{Context, Result, bail};
use std::io::{Cursor, Read};
use std::path::Path;

pub const STORE_ARTIFACT_IDENTITY_MISMATCH: &str = "STORE_ARTIFACT_IDENTITY_MISMATCH";

enum Extracted {
    Identity(String),
    Unsupported(&'static str),
}

/// Verify `artifact` matches `expected`; on mismatch fail before any
/// credential is loaded.
pub fn verify(artifact: &Path, expected: &str) -> Result<()> {
    match extract(artifact)? {
        Extracted::Identity(found) if found == expected => Ok(()),
        Extracted::Identity(found) => bail!(
            "{STORE_ARTIFACT_IDENTITY_MISMATCH}: {} contains `{found}`, but lingxia.yaml \
             expects `{expected}`. Package it again: `lingxia package`.",
            artifact.display()
        ),
        Extracted::Unsupported(why) => {
            eprintln!(
                "note: artifact identity not verified for {} ({why})",
                artifact.display()
            );
            Ok(())
        }
    }
}

/// Refuses a bundle Google Play cannot take for its signature: none, or the debug key's, which
/// the Gradle build falls back to without a release keystore.
pub fn verify_bundle_signature(artifact: &Path) -> Result<()> {
    let file =
        std::fs::File::open(artifact).with_context(|| format!("open {}", artifact.display()))?;
    let mut zip =
        zip::ZipArchive::new(file).with_context(|| format!("read {}", artifact.display()))?;
    let signatures: Vec<usize> = (0..zip.len())
        .filter(|i| {
            zip.name_for_index(*i)
                .and_then(|name| name.ok())
                .is_some_and(|name| {
                    name.starts_with("META-INF/")
                        && [".RSA", ".DSA", ".EC"]
                            .iter()
                            .any(|ext| name.ends_with(ext))
                })
        })
        .collect();
    let how =
        "Set the release keystore (RELEASE_* in android/keystore.properties) and package again.";
    if signatures.is_empty() {
        bail!("{} is not signed. {how}", artifact.display());
    }
    for index in signatures {
        let mut block = Vec::new();
        zip.by_index(index)?.read_to_end(&mut block)?;
        if block.windows(13).any(|bytes| bytes == b"Android Debug") {
            bail!("{} is signed with the debug key. {how}", artifact.display());
        }
    }
    Ok(())
}

fn extract(artifact: &Path) -> Result<Extracted> {
    let ext = artifact
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "ipa" => ipa_identity(artifact),
        "hap" | "app" => harmony_identity(artifact),
        "msix" => {
            let bytes =
                std::fs::read(artifact).with_context(|| format!("read {}", artifact.display()))?;
            msix_identity(&bytes)
        }
        "msixupload" => {
            // A .msixupload is a zip wrapping the .msix; check the inner one.
            let file = std::fs::File::open(artifact)
                .with_context(|| format!("open {}", artifact.display()))?;
            let mut zip = zip::ZipArchive::new(file)
                .with_context(|| format!("read {}", artifact.display()))?;
            let inner = (0..zip.len()).find_map(|i| {
                let name = zip.name_for_index(i)?.ok()?.into_owned();
                name.to_ascii_lowercase().ends_with(".msix").then_some(i)
            });
            match inner {
                Some(index) => {
                    let mut bytes = Vec::new();
                    zip.by_index(index)?.read_to_end(&mut bytes)?;
                    msix_identity(&bytes)
                }
                None => Ok(Extracted::Unsupported("no .msix inside the .msixupload")),
            }
        }
        "apk" | "aab" => Ok(Extracted::Unsupported(
            "Android manifests are binary-encoded; the store validates the package name",
        )),
        "pkg" => Ok(Extracted::Unsupported(
            "pkg archives cannot be inspected offline; App Store Connect validates the bundle id",
        )),
        _ => Ok(Extracted::Unsupported("unknown artifact format")),
    }
}

/// IPA: `Payload/<App>.app/Info.plist` → `CFBundleIdentifier`.
fn ipa_identity(artifact: &Path) -> Result<Extracted> {
    let value = ipa_plist(artifact)?;
    let bundle_id = value
        .as_dictionary()
        .and_then(|d| d.get("CFBundleIdentifier"))
        .and_then(|v| v.as_string())
        .context("Info.plist has no CFBundleIdentifier")?;
    Ok(Extracted::Identity(bundle_id.to_string()))
}

pub fn ipa_build_selection(artifact: &Path) -> Result<super::processing::BuildSelection> {
    let value = ipa_plist(artifact)?;
    let dict = value
        .as_dictionary()
        .context("Info.plist is not a dictionary")?;
    let field = |key| -> Result<String> {
        Ok(dict
            .get(key)
            .and_then(plist::Value::as_string)
            .filter(|s| !s.trim().is_empty())
            .with_context(|| format!("Info.plist has no {key}"))?
            .to_owned())
    };
    Ok(super::processing::BuildSelection {
        version: Some(field("CFBundleShortVersionString")?),
        build_number: Some(field("CFBundleVersion")?),
    })
}

fn ipa_plist(artifact: &Path) -> Result<plist::Value> {
    let file =
        std::fs::File::open(artifact).with_context(|| format!("open {}", artifact.display()))?;
    let mut zip =
        zip::ZipArchive::new(file).with_context(|| format!("read {}", artifact.display()))?;
    let plist_index = (0..zip.len()).find_map(|i| {
        let name = zip.name_for_index(i)?.ok()?;
        let mut parts = name.split('/');
        (parts.next() == Some("Payload")
            && parts.next().is_some_and(|p| p.ends_with(".app"))
            && parts.next() == Some("Info.plist")
            && parts.next().is_none())
        .then_some(i)
    });
    let index = plist_index.context("no Payload/*.app/Info.plist found")?;
    let mut bytes = Vec::new();
    zip.by_index(index)?.read_to_end(&mut bytes)?;
    plist::Value::from_reader(Cursor::new(bytes)).context("parse Info.plist")
}

/// Harmony `.app` / `.hap`: `pack.info` JSON → `summary.app.bundleName`.
fn harmony_identity(artifact: &Path) -> Result<Extracted> {
    let file =
        std::fs::File::open(artifact).with_context(|| format!("open {}", artifact.display()))?;
    let mut zip =
        zip::ZipArchive::new(file).with_context(|| format!("read {}", artifact.display()))?;
    let Ok(mut entry) = zip.by_name("pack.info") else {
        return Ok(Extracted::Unsupported("no pack.info in the package"));
    };
    let mut text = String::new();
    entry.read_to_string(&mut text)?;
    let json: serde_json::Value = serde_json::from_str(&text).context("parse pack.info")?;
    let bundle_name = json
        .pointer("/summary/app/bundleName")
        .and_then(|v| v.as_str())
        .context("pack.info has no summary.app.bundleName")?;
    Ok(Extracted::Identity(bundle_name.to_string()))
}

/// MSIX: `AppxManifest.xml` → `<Identity Name="...">`.
fn msix_identity(msix_bytes: &[u8]) -> Result<Extracted> {
    let mut zip = zip::ZipArchive::new(Cursor::new(msix_bytes)).context("read msix")?;
    let Ok(mut entry) = zip.by_name("AppxManifest.xml") else {
        return Ok(Extracted::Unsupported("no AppxManifest.xml in the msix"));
    };
    let mut text = String::new();
    entry.read_to_string(&mut text)?;
    let identity = text
        .split("<Identity")
        .nth(1)
        .and_then(|after| after.split("Name=\"").nth(1))
        .and_then(|after| after.split('"').next())
        .context("AppxManifest.xml has no Identity Name")?;
    Ok(Extracted::Identity(identity.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn write_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut buffer);
        for (name, bytes) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
        buffer.into_inner()
    }

    #[test]
    fn ipa_processing_selection_uses_main_app_versions() {
        let temp = tempfile::TempDir::new().unwrap();
        let path = temp.path().join("app.ipa");
        let plist = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleShortVersionString</key><string>2.3</string>
<key>CFBundleVersion</key><string>47</string>
</dict></plist>"#;
        let bytes = write_zip(&[
            (
                "Payload/My.app/PlugIns/Extension.appex/Info.plist",
                b"not the main app",
            ),
            ("Payload/My.app/Info.plist", plist),
        ]);
        std::fs::write(&path, bytes).unwrap();
        let build = ipa_build_selection(&path).unwrap();
        assert_eq!(build.version.as_deref(), Some("2.3"));
        assert_eq!(build.build_number.as_deref(), Some("47"));
        assert!(
            super::super::appstore::upload_selection(
                &path,
                &super::super::processing::BuildSelection {
                    version: Some("2.3".into()),
                    build_number: Some("46".into()),
                }
            )
            .is_err()
        );
    }

    #[test]
    fn ipa_identity_matches_and_mismatches() {
        let plist = br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>com.example.app</string>
</dict></plist>"#;
        let bytes = write_zip(&[("Payload/My.app/Info.plist", plist)]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("My.ipa");
        std::fs::write(&path, bytes).unwrap();

        verify(&path, "com.example.app").unwrap();
        let err = verify(&path, "com.example.app.dev")
            .unwrap_err()
            .to_string();
        assert!(err.starts_with(STORE_ARTIFACT_IDENTITY_MISMATCH));
        assert!(err.contains("com.example.app"));
    }

    #[test]
    fn hap_identity_from_pack_info() {
        let pack = br#"{"summary":{"app":{"bundleName":"com.example.demo"}}}"#;
        let bytes = write_zip(&[("pack.info", pack)]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.hap");
        std::fs::write(&path, bytes).unwrap();

        verify(&path, "com.example.demo").unwrap();
        assert!(verify(&path, "com.other").is_err());
    }

    #[test]
    fn msix_identity_from_manifest() {
        let manifest = br#"<?xml version="1.0"?>
<Package><Identity Name="Example.App" Publisher="CN=E" Version="1.0.0.0" /></Package>"#;
        let bytes = write_zip(&[("AppxManifest.xml", manifest)]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.msix");
        std::fs::write(&path, bytes).unwrap();

        verify(&path, "Example.App").unwrap();
        assert!(verify(&path, "Other.App").is_err());
    }

    #[test]
    fn a_bundle_needs_a_release_signature() {
        let dir = tempfile::tempdir().unwrap();
        let check = |entries: &[(&str, &[u8])]| {
            let path = dir.path().join("app.aab");
            std::fs::write(&path, write_zip(entries)).unwrap();
            verify_bundle_signature(&path).map_err(|error| error.to_string())
        };
        let manifest: (&str, &[u8]) = ("base/manifest/AndroidManifest.xml", b"x");
        assert!(check(&[manifest]).unwrap_err().contains("not signed"));
        let debug: &[u8] = b"..CN=Android Debug, O=Android..";
        let error = check(&[manifest, ("META-INF/ANDROIDD.RSA", debug)]).unwrap_err();
        assert!(error.contains("debug key"), "{error}");
        check(&[manifest, ("META-INF/RELEASE.RSA", b"..CN=Example..")]).unwrap();
    }

    #[test]
    fn unverifiable_formats_are_skipped_with_note() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.apk");
        std::fs::write(&path, b"binary").unwrap();
        verify(&path, "com.example.app").unwrap();
    }
}
