//! Update signing: sign opaque manifest bytes, verify then parse.
//!
//! The manifest carries its own authenticated `v`; the transport carries its
//! version in the endpoint path. Neither belongs in an unsigned envelope field.

use crate::UpdatePackageInfo;
use crate::error::UpdateError;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use lingxia_host_config::{AppEnv, env, service_env};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_SIGNED_BYTES: usize = 8 * 1024;
const MAX_SIGNATURES: usize = 2;
const MAX_PUBLIC_KEYS: usize = 2;

/// Opaque envelope carried on check-update. Providers must not reserialize `signed`.
///
/// Carries no scheme identifier. The transport is versioned by its endpoint
/// path and the manifest by the authenticated `v` inside `signed`; a third
/// identifier, sitting *outside* the signature where a caller controls it,
/// would only invite a client to pick its verification by what it was handed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAuthentication {
    pub signed: String,
    pub signatures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignRequest<'a> {
    pub kind: &'a str,
    pub target_id: &'a str,
    /// Empty for host packages; the publish channel for lxapps/plugins.
    pub channel: &'a str,
    pub platform: &'a str,
    pub version: &'a str,
    pub sha256: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateVerifyTarget {
    pub kind: String,
    pub target_id: String,
    pub channel: String,
    pub platform: String,
    pub exact_version: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct ManifestWire {
    v: u32,
    kind: String,
    #[serde(rename = "targetId")]
    target_id: String,
    channel: String,
    platform: String,
    version: String,
    sha256: String,
}

pub fn archive_sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(digest.len() * 2);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn encode_base64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode_base64url(value: &str) -> Result<Vec<u8>, UpdateError> {
    URL_SAFE_NO_PAD
        .decode(value.trim().as_bytes())
        .map_err(|e| UpdateError::invalid_parameter(format!("invalid base64url: {e}")))
}

pub fn compact_manifest(req: &SignRequest<'_>) -> Result<Vec<u8>, UpdateError> {
    let wire = ManifestWire {
        v: 1,
        kind: req.kind.to_string(),
        target_id: req.target_id.to_string(),
        channel: req.channel.to_string(),
        platform: req.platform.to_string(),
        version: req.version.to_string(),
        sha256: req.sha256.to_string(),
    };
    serde_json::to_vec(&wire)
        .map_err(|e| UpdateError::runtime(format!("encode update manifest: {e}")))
}

pub fn public_key_base64url(seed: &[u8; 32]) -> String {
    encode_base64url(SigningKey::from_bytes(seed).verifying_key().as_bytes())
}

pub fn parse_signing_seed(value: &str) -> Result<[u8; 32], UpdateError> {
    decode_base64url(value.trim())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| {
            UpdateError::invalid_parameter(
                "update signing key must be the base64url 32-byte Ed25519 seed itself, not a file path",
            )
        })
}

pub fn sign_package(
    seed: &[u8; 32],
    req: &SignRequest<'_>,
) -> Result<UpdateAuthentication, UpdateError> {
    let manifest = compact_manifest(req)?;
    let signature = SigningKey::from_bytes(seed).sign(&manifest).to_bytes();
    Ok(UpdateAuthentication {
        signed: encode_base64url(&manifest),
        signatures: vec![encode_base64url(&signature)],
    })
}

pub fn env_requires_signature(env: AppEnv) -> bool {
    env == AppEnv::Prod
}

/// Whether host app updates require a signature, independent of service env.
pub fn host_requires_signature() -> bool {
    env_requires_signature(env())
}

/// Package-backed prod checks need embedded public keys. The host store-only
/// version signal is handled separately and may be unsigned.
pub fn check_update_enabled(trusted_public_keys: &[String]) -> bool {
    !host_requires_signature() || !trusted_public_keys.is_empty()
}

/// The dev service does not require signed lxapps or plugins on any channel.
/// Host app packages always follow the immutable build environment.
fn package_requires_signature(build_env: AppEnv, running_service_env: AppEnv, kind: &str) -> bool {
    env_requires_signature(build_env)
        && !(running_service_env == AppEnv::Dev && matches!(kind, "lxapp" | "lxplugin"))
}

/// Dev-service lxapps/plugins can be checked without embedded keys.
pub fn check_package_update_enabled(kind: &str, trusted_public_keys: &[String]) -> bool {
    !package_requires_signature(env(), service_env(), kind) || !trusted_public_keys.is_empty()
}

pub fn sign_package_from_key(
    env: AppEnv,
    key: Option<&str>,
    req: &SignRequest<'_>,
) -> Result<Option<UpdateAuthentication>, UpdateError> {
    let key = key.map(str::trim).filter(|value| !value.is_empty());
    match (env_requires_signature(env), key) {
        (true, None) => Err(UpdateError::invalid_parameter(format!(
            "{env} publish requires --update-signing-key"
        ))),
        (false, None) => Ok(None),
        (_, Some(value)) => {
            let seed = parse_signing_seed(value)?;
            sign_package(&seed, req).map(Some)
        }
    }
}

pub fn verify_checked_update(
    package: UpdatePackageInfo,
    target: &UpdateVerifyTarget,
    trusted_public_keys: &[String],
) -> Result<UpdatePackageInfo, UpdateError> {
    verify_checked_update_in_env(package, target, trusted_public_keys, env(), service_env())
}

/// [`verify_checked_update`] by the rule of a prod build, whatever this build is: on the prod
/// service the package must be signed.
pub fn verify_checked_update_as_prod_build(
    package: UpdatePackageInfo,
    target: &UpdateVerifyTarget,
    trusted_public_keys: &[String],
) -> Result<UpdatePackageInfo, UpdateError> {
    verify_checked_update_in_env(
        package,
        target,
        trusted_public_keys,
        AppEnv::Prod,
        service_env(),
    )
}

/// Whether `keys` are at most two Ed25519 public keys, base64url.
pub fn verify_trusted_keys(keys: &[String]) -> Result<(), UpdateError> {
    if keys.len() > MAX_PUBLIC_KEYS {
        return Err(UpdateError::invalid_parameter(
            "at most two trusted public keys are allowed",
        ));
    }
    decode_public_keys(keys).map(|_| ())
}

fn verify_checked_update_in_env(
    mut package: UpdatePackageInfo,
    target: &UpdateVerifyTarget,
    trusted_public_keys: &[String],
    build_env: AppEnv,
    running_service_env: AppEnv,
) -> Result<UpdatePackageInfo, UpdateError> {
    // Only the running service env waives verification, never the requested
    // channel: switching to dev goes through the trusted control app.
    let signature_required =
        package_requires_signature(build_env, running_service_env, &target.kind);
    if trusted_public_keys.is_empty() && !signature_required {
        return Ok(package);
    }

    let Some(auth) = package.authentication.as_ref() else {
        if signature_required {
            return Err(UpdateError::invalid_parameter(format!(
                "{} builds require signed updates ({} channel package is unsigned)",
                build_env, target.channel
            )));
        }
        return Ok(package);
    };

    if auth.signatures.is_empty() || auth.signatures.len() > MAX_SIGNATURES {
        return Err(UpdateError::invalid_parameter(
            "authentication must include 1 or 2 signatures",
        ));
    }
    if trusted_public_keys.is_empty() {
        return Err(UpdateError::invalid_parameter(
            "no trusted update public keys are embedded in this build",
        ));
    }
    if trusted_public_keys.len() > MAX_PUBLIC_KEYS {
        return Err(UpdateError::invalid_parameter(
            "at most two trusted update public keys are allowed",
        ));
    }

    let signed = decode_base64url(&auth.signed)?;
    if signed.len() > MAX_SIGNED_BYTES {
        return Err(UpdateError::invalid_parameter(
            "signed manifest is too large",
        ));
    }
    let keys = decode_public_keys(trusted_public_keys)?;
    let mut accepted = false;
    for signature_b64 in &auth.signatures {
        let signature = decode_signature(signature_b64)?;
        if keys
            .iter()
            .any(|key| key.verify_strict(&signed, &signature).is_ok())
        {
            accepted = true;
            break;
        }
    }
    if !accepted {
        return Err(UpdateError::invalid_parameter(
            "update authentication signature is invalid",
        ));
    }

    let manifest: ManifestWire = serde_json::from_slice(&signed)
        .map_err(|e| UpdateError::invalid_parameter(format!("signed manifest is not JSON: {e}")))?;
    bind_manifest(&manifest, target)?;
    if target.kind != "app" && manifest.sha256.trim().is_empty() {
        return Err(UpdateError::invalid_parameter(
            "signed package manifest requires sha256",
        ));
    }

    package.version = manifest.version;
    package.checksum_sha256 = manifest.sha256;
    Ok(package)
}

pub fn verify_archive_bytes(data: &[u8], expected_sha256: &str) -> Result<(), UpdateError> {
    let actual = archive_sha256_hex(data);
    if actual != expected_sha256 {
        return Err(UpdateError::invalid_parameter(format!(
            "archive sha256 mismatch: expected {expected_sha256}, got {actual}"
        )));
    }
    Ok(())
}

pub fn embedded_update_public_keys() -> Vec<String> {
    lingxia_host_config::app_config()
        .map(|config| config.update_trusted_public_keys.clone())
        .unwrap_or_default()
}

pub fn host_update_platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(all(target_os = "linux", target_env = "ohos")) {
        "harmony"
    } else {
        "any"
    }
}

fn bind_manifest(manifest: &ManifestWire, target: &UpdateVerifyTarget) -> Result<(), UpdateError> {
    if manifest.v != 1 {
        return Err(UpdateError::invalid_parameter(
            "signed manifest v must be 1",
        ));
    }
    if manifest.kind != target.kind {
        return Err(UpdateError::invalid_parameter(
            "signed kind does not match target",
        ));
    }
    if manifest.target_id != target.target_id {
        return Err(UpdateError::invalid_parameter(
            "signed targetId does not match target",
        ));
    }
    if manifest.channel != target.channel {
        return Err(UpdateError::invalid_parameter(
            "signed channel does not match target",
        ));
    }
    if manifest.platform != target.platform {
        return Err(UpdateError::invalid_parameter(
            "signed platform does not match target",
        ));
    }
    if let Some(expected) = target.exact_version.as_deref()
        && manifest.version != expected
    {
        return Err(UpdateError::invalid_parameter(
            "signed version does not match requested targetVersion",
        ));
    }
    Ok(())
}

fn decode_public_keys(keys: &[String]) -> Result<Vec<VerifyingKey>, UpdateError> {
    keys.iter()
        .map(|key| {
            let bytes = decode_fixed(key, 32, "public key")?;
            let raw: [u8; 32] = bytes
                .try_into()
                .map_err(|_| UpdateError::invalid_parameter("public key must be 32 bytes"))?;
            VerifyingKey::from_bytes(&raw).map_err(|e| {
                UpdateError::invalid_parameter(format!("invalid Ed25519 public key: {e}"))
            })
        })
        .collect()
}

fn decode_signature(value: &str) -> Result<Signature, UpdateError> {
    let bytes = decode_fixed(value, 64, "signature")?;
    let raw: [u8; 64] = bytes
        .try_into()
        .map_err(|_| UpdateError::invalid_parameter("signature must be 64 bytes"))?;
    Ok(Signature::from_bytes(&raw))
}

fn decode_fixed(value: &str, expected_len: usize, label: &str) -> Result<Vec<u8>, UpdateError> {
    let bytes = decode_base64url(value)?;
    if bytes.len() != expected_len {
        return Err(UpdateError::invalid_parameter(format!(
            "{label} must be {expected_len} bytes"
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7u8; 32];
    const ARCHIVE: &[u8] = b"lingxia-update-golden-archive";

    fn request(sha256: &str) -> SignRequest<'_> {
        SignRequest {
            kind: "lxapp",
            target_id: "shop",
            channel: "release",
            platform: "any",
            version: "1.2.3",
            sha256,
        }
    }

    fn target() -> UpdateVerifyTarget {
        UpdateVerifyTarget {
            kind: "lxapp".into(),
            target_id: "shop".into(),
            channel: "release".into(),
            platform: "any".into(),
            exact_version: None,
        }
    }

    fn package(auth: Option<UpdateAuthentication>, sha256: &str, size: u64) -> UpdatePackageInfo {
        UpdatePackageInfo {
            version: "1.2.3".into(),
            url: "https://cdn.example.com/pkg".into(),
            checksum_sha256: sha256.into(),
            size: Some(size),
            release_notes: None,
            min_runtime: None,
            authentication: auth,
        }
    }

    #[test]
    fn matching_key_accepts_signed_artifact() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let auth = sign_package(&SEED, &request(&sha256)).unwrap();
        let keys = [public_key_base64url(&SEED)];
        let verified =
            verify_checked_update(package(Some(auth), &sha256, size), &target(), &keys).unwrap();
        assert_eq!(verified.checksum_sha256, sha256);
        verify_archive_bytes(ARCHIVE, &verified.checksum_sha256).unwrap();
    }

    #[test]
    fn lxapp_manifest_cannot_have_empty_sha256() {
        let auth = sign_package(&SEED, &request("")).unwrap();
        let keys = [public_key_base64url(&SEED)];
        assert!(verify_checked_update(package(Some(auth), "", 0), &target(), &keys).is_err());
    }

    #[test]
    fn test_seed_public_key_is_stable() {
        assert_eq!(
            public_key_base64url(&SEED),
            "6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"
        );
    }

    #[test]
    fn flipped_archive_byte_rejects() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let auth = sign_package(&SEED, &request(&sha256)).unwrap();
        let keys = [public_key_base64url(&SEED)];
        let verified =
            verify_checked_update(package(Some(auth), &sha256, size), &target(), &keys).unwrap();
        let mut tampered = ARCHIVE.to_vec();
        tampered[0] ^= 0xff;
        assert!(verify_archive_bytes(&tampered, &verified.checksum_sha256).is_err());
    }

    #[test]
    fn flipped_signed_json_field_rejects() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let mut auth = sign_package(&SEED, &request(&sha256)).unwrap();
        let original = decode_base64url(&auth.signed).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&original).unwrap();
        value["version"] = serde_json::json!("9.9.9");
        auth.signed = encode_base64url(&serde_json::to_vec(&value).unwrap());
        let keys = [public_key_base64url(&SEED)];
        assert!(
            verify_checked_update(package(Some(auth), &sha256, size), &target(), &keys).is_err()
        );
    }

    #[test]
    fn flipped_signature_rejects() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let mut auth = sign_package(&SEED, &request(&sha256)).unwrap();
        let mut sig = decode_base64url(&auth.signatures[0]).unwrap();
        sig[0] ^= 0xff;
        auth.signatures[0] = encode_base64url(&sig);
        let keys = [public_key_base64url(&SEED)];
        assert!(
            verify_checked_update(package(Some(auth), &sha256, size), &target(), &keys).is_err()
        );
    }

    #[test]
    fn release_unsigned_rejects() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let err = verify_checked_update(package(None, &sha256, size), &target(), &[]).unwrap_err();
        assert!(err.to_string().contains("require signed updates"), "{err}");
    }

    #[test]
    fn publishing_requires_a_signature_in_prod() {
        assert!(!env_requires_signature(AppEnv::Dev));
        assert!(env_requires_signature(AppEnv::Prod));
    }

    #[test]
    fn check_update_enabled_follows_this_build_and_its_keys() {
        // Tests run with no `app.json`, so the host env defaults to
        // prod — the safe default, and the one that makes the assertions
        // below meaningful.
        assert!(host_requires_signature());
        assert!(!check_update_enabled(&[]));
        assert!(check_update_enabled(&[public_key_base64url(&SEED)]));
    }

    #[test]
    fn asking_for_the_draft_channel_does_not_waive_a_prod_build() {
        // The attack this closes: an App Link query or
        // `lx.nav.go({ app, channel: 'draft' })` picks the channel an
        // lxapp is fetched on. Keying the waiver on that let anyone who could
        // hand a prod device a link be served an unsigned package.
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let mut dev = target();
        dev.channel = "draft".into();

        let err = verify_checked_update(package(None, &sha256, size), &dev, &[]).unwrap_err();
        assert!(err.to_string().contains("require signed updates"), "{err}");

        // Nor with keys embedded: an unsigned package is still refused.
        let keys = [public_key_base64url(&SEED)];
        assert!(verify_checked_update(package(None, &sha256, size), &dev, &keys).is_err());
    }

    #[test]
    fn dev_service_policy_preserves_prod_host_verification() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let keys = [public_key_base64url(&SEED)];
        for build_env in [AppEnv::Dev, AppEnv::Prod] {
            for running_service_env in [AppEnv::Dev, AppEnv::Prod] {
                for kind in ["app", "lxapp", "lxplugin"] {
                    for channel in ["draft", "release", ""] {
                        let mut t = target();
                        t.kind = kind.into();
                        t.channel = channel.into();
                        let required = build_env == AppEnv::Prod
                            && !(running_service_env == AppEnv::Dev && kind != "app");
                        assert_eq!(
                            package_requires_signature(build_env, running_service_env, kind),
                            required,
                        );
                        for trusted_keys in [&[][..], &keys[..]] {
                            let result = verify_checked_update_in_env(
                                package(None, &sha256, ARCHIVE.len() as u64),
                                &t,
                                trusted_keys,
                                build_env,
                                running_service_env,
                            );
                            assert_eq!(
                                result.is_err(),
                                required,
                                "{build_env:?}/{running_service_env:?}/{kind}/{channel}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_signature_no_key_can_check_counts_on_the_dev_service_only() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        for (service, accepted) in [(AppEnv::Dev, true), (AppEnv::Prod, false)] {
            let auth = sign_package(&SEED, &request(&sha256)).unwrap();
            let result = verify_checked_update_in_env(
                package(Some(auth), &sha256, ARCHIVE.len() as u64),
                &target(),
                &[],
                AppEnv::Prod,
                service,
            );
            assert_eq!(result.is_ok(), accepted, "{service}");
        }
    }

    #[test]
    fn dev_service_draft_still_verifies_supplied_signatures_when_keys_exist() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let mut draft = target();
        draft.channel = "draft".into();
        let mut req = request(&sha256);
        req.channel = "draft";
        let auth = sign_package(&SEED, &req).unwrap();
        let keys = [public_key_base64url(&SEED)];
        verify_checked_update_in_env(
            package(Some(auth.clone()), &sha256, ARCHIVE.len() as u64),
            &draft,
            &keys,
            AppEnv::Prod,
            AppEnv::Dev,
        )
        .unwrap();
        let mut corrupt = auth;
        corrupt.signatures[0] = encode_base64url(&[0u8; 64]);
        assert!(
            verify_checked_update_in_env(
                package(Some(corrupt), &sha256, ARCHIVE.len() as u64),
                &draft,
                &keys,
                AppEnv::Prod,
                AppEnv::Dev,
            )
            .is_err()
        );
    }

    #[test]
    fn a_prod_build_opens_a_draft_lxapp_only_when_it_is_signed_for_it() {
        // The channel still binds the manifest, so a draft-channel package
        // is openable on a prod host — but only one a trusted key signed
        // for the draft channel.
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let mut dev = target();
        dev.channel = "draft".into();
        let mut req = request(&sha256);
        req.channel = "draft";
        let auth = sign_package(&SEED, &req).unwrap();
        let keys = [public_key_base64url(&SEED)];
        verify_checked_update(package(Some(auth), &sha256, size), &dev, &keys).unwrap();

        // A package signed for release does not satisfy a draft request.
        let release_auth = sign_package(&SEED, &request(&sha256)).unwrap();
        assert!(
            verify_checked_update(package(Some(release_auth), &sha256, size), &dev, &keys).is_err()
        );
    }

    #[test]
    fn dev_env_allows_unsigned_updates() {
        assert!(!env_requires_signature(AppEnv::Dev));
    }

    #[test]
    fn draft_invalid_envelope_rejects() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let size = ARCHIVE.len() as u64;
        let mut auth = sign_package(&SEED, &request(&sha256)).unwrap();
        auth.signatures[0] = encode_base64url(&[0u8; 64]);
        let mut dev = target();
        dev.channel = "draft".into();
        let keys = [public_key_base64url(&SEED)];
        assert!(verify_checked_update(package(Some(auth), &sha256, size), &dev, &keys).is_err());
    }

    #[test]
    fn prod_publish_without_key_fails() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let err = sign_package_from_key(AppEnv::Prod, None, &request(&sha256)).unwrap_err();
        assert!(err.to_string().contains("--update-signing-key"));
    }

    #[test]
    fn prod_publish_signs_the_seed_parameter() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let req = request(&sha256);
        let seed = encode_base64url(&SEED);
        let auth = sign_package_from_key(AppEnv::Prod, Some(&seed), &req)
            .unwrap()
            .unwrap();
        assert_eq!(auth, sign_package(&SEED, &req).unwrap());
        let err = sign_package_from_key(AppEnv::Prod, Some("/tmp/update.key"), &req).unwrap_err();
        assert!(err.to_string().contains("not a file path"), "{err}");
    }

    #[test]
    fn prod_draft_publish_without_key_fails() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        let mut req = request(&sha256);
        req.channel = "draft";
        let err = sign_package_from_key(AppEnv::Prod, None, &req).unwrap_err();
        assert!(err.to_string().contains("prod publish"));
    }

    #[test]
    fn dev_publish_without_key_is_unsigned() {
        let sha256 = archive_sha256_hex(ARCHIVE);
        assert!(
            sign_package_from_key(AppEnv::Dev, None, &request(&sha256),)
                .unwrap()
                .is_none()
        );
    }
}
