//! Provisioning orchestration for iOS code signing.
//!
//! This module coordinates the complete provisioning workflow:
//! 1. Register device with Apple Developer Portal
//! 2. Obtain or create a development certificate
//! 3. Create or update App ID
//! 4. Generate provisioning profile
//! 5. Sign the app bundle
//!
//! Uses a temporary keychain to avoid password prompts.

use anyhow::{Context, Result, anyhow, bail};
use colored::Colorize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::permission_cache::{PermissionCache, PermissionPlatform};

use super::asc::AppStoreConnectClient;
use super::auth::{AuthCredentials, CachedSigningIdentity};
use super::capabilities;
use super::capabilities::AssociatedHosts;
use super::developer_services;
use super::developer_services::DeveloperServicesClient;
use super::devicectl::{ConnectedDevice, DeviceCtl};
use super::grandslam::DeviceInfo;
use super::keychain::{KeychainManager, generate_csr};
use super::signer::{Signer, extract_entitlements_from_profile};
use crate::resolver::{AppleChannel, AppleNeed, AuthSource, ResolvedAppleAuth};
use crate::wallet::Wallet;

/// Result of the provisioning process
#[derive(Debug)]
pub struct ProvisioningResult {
    /// The signing identity (certificate SHA-1 fingerprint)
    pub signing_identity: String,
    /// The provisioning profile data (mobileprovision)
    pub profile_data: Vec<u8>,
    /// The new bundle ID (may be different from original for free accounts)
    pub bundle_id: String,
    /// Entitlements extracted from the profile
    pub entitlements: Vec<u8>,
    /// Certificate data (DER format) + private key (PEM format).
    /// Present when a fresh certificate was created; absent when reusing a Keychain identity.
    pub identity_material: Option<IdentityMaterial>,
}

/// Fresh certificate + private key for signing.
#[derive(Debug)]
pub struct IdentityMaterial {
    pub cert_data: Vec<u8>,
    pub private_key: String,
}

/// Temporary keychain for signing operations
pub struct TempKeychain {
    path: PathBuf,
    password: String,
}

impl TempKeychain {
    /// Create a new temporary keychain
    pub fn new() -> Result<Self> {
        let name = format!("lingxia-{}", std::process::id());
        let path = std::env::temp_dir().join(format!("{}.keychain-db", name));
        let password = "lingxia-signing";

        // Delete existing keychain if it exists
        if path.exists() {
            let _ = Command::new("security")
                .args(["delete-keychain", path.to_str().unwrap()])
                .output();
        }

        // Create new keychain
        let status = Command::new("security")
            .args(["create-keychain", "-p", password, path.to_str().unwrap()])
            .status()
            .context("Failed to create temporary keychain")?;

        if !status.success() {
            return Err(anyhow!("Failed to create temporary keychain"));
        }

        // Unlock the keychain
        let _ = Command::new("security")
            .args(["unlock-keychain", "-p", password, path.to_str().unwrap()])
            .status();

        // Set keychain settings (no auto-lock, no timeout)
        let _ = Command::new("security")
            .args(["set-keychain-settings", path.to_str().unwrap()])
            .output();

        // Add to search list so codesign can find it
        let output = Command::new("security")
            .args(["list-keychains", "-d", "user"])
            .output()
            .context("Failed to list keychains")?;

        let existing = String::from_utf8_lossy(&output.stdout);
        let mut keychains: Vec<String> = existing
            .lines()
            .map(|l| l.trim().trim_matches('"').to_string())
            .filter(|s| !s.is_empty())
            .collect();

        keychains.insert(0, path.to_str().unwrap().to_string());

        let _ = Command::new("security")
            .arg("list-keychains")
            .arg("-d")
            .arg("user")
            .arg("-s")
            .args(&keychains)
            .output();

        Ok(Self {
            path,
            password: password.to_string(),
        })
    }

    /// Get the keychain path
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Import a certificate (DER) + private key (PEM) into the keychain.
    pub fn import_identity(&self, cert_der: &[u8], key_pem: &str) -> Result<()> {
        use std::io::Write;

        let mut cert_file = tempfile::Builder::new()
            .suffix(".cer")
            .tempfile()
            .context("Failed to create cert temp file")?;
        cert_file
            .write_all(cert_der)
            .context("Failed to write certificate")?;

        let mut key_file = tempfile::Builder::new()
            .suffix(".pem")
            .tempfile()
            .context("Failed to create key temp file")?;
        let key_pem = keychain_importable_private_key_pem(key_pem)?;
        key_file
            .write_all(key_pem.as_bytes())
            .context("Failed to write private key")?;

        self.security_import(cert_file.path(), None)
            .context("Failed to import certificate into keychain")?;
        self.security_import(key_file.path(), None)
            .context("Failed to import private key into keychain")?;

        self.configure_codesign_access();
        Ok(())
    }

    fn security_import(&self, path: &Path, password: Option<&str>) -> Result<()> {
        let mut cmd = Command::new("security");
        cmd.arg("import")
            .arg(path.to_str().unwrap())
            .arg("-k")
            .arg(self.path.to_str().unwrap())
            .args(["-T", "/usr/bin/codesign"])
            .args(["-T", "/usr/bin/security"]);

        if let Some(pw) = password {
            cmd.arg("-P").arg(pw);
        }

        let output = cmd.output().context("Failed to run security import")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!("security import failed: {}", stderr));
        }

        Ok(())
    }

    fn configure_codesign_access(&self) {
        // Set partition list to allow codesign without prompts
        let _ = Command::new("security")
            .args([
                "set-key-partition-list",
                "-S",
                "apple-tool:,apple:,codesign:",
                "-s",
                "-k",
                &self.password,
                self.path.to_str().unwrap(),
            ])
            .output();
    }
}

fn keychain_importable_private_key_pem(key_pem: &str) -> Result<String> {
    if key_pem.contains("-----BEGIN RSA PRIVATE KEY-----") {
        return Ok(key_pem.to_string());
    }

    if key_pem.contains("-----BEGIN PRIVATE KEY-----") {
        use rsa::pkcs1::EncodeRsaPrivateKey;
        use rsa::pkcs8::DecodePrivateKey;

        let key = rsa::PrivateKey::from_pkcs8_pem(key_pem)
            .context("Failed to parse cached PKCS#8 private key")?;
        let pem = key
            .to_pkcs1_pem(rsa::pkcs1::LineEnding::LF)
            .context("Failed to convert private key for keychain import")?;
        return Ok(pem.to_string());
    }

    Ok(key_pem.to_string())
}

impl Drop for TempKeychain {
    fn drop(&mut self) {
        let self_path = self.path.to_str().unwrap_or("");

        // Remove this keychain from the search list
        let output = Command::new("security")
            .args(["list-keychains", "-d", "user"])
            .output();

        if let Ok(output) = output {
            let existing = String::from_utf8_lossy(&output.stdout);
            let keychains: Vec<String> = existing
                .lines()
                .map(|l| l.trim().trim_matches('"').to_string())
                .filter(|s| !s.is_empty() && s != self_path)
                .collect();

            let _ = Command::new("security")
                .arg("list-keychains")
                .arg("-d")
                .arg("user")
                .arg("-s")
                .args(&keychains)
                .output();
        }

        // Delete the keychain
        let _ = Command::new("security")
            .args(["delete-keychain", self_path])
            .output();
    }
}

/// Provisioning context for iOS app signing
pub struct ProvisioningContext {
    /// Resolved Apple credentials (wallet or CI env)
    auth: ResolvedAppleAuth,
    /// Target device UDID
    target_device_udid: String,
    /// Target device name
    target_device_name: String,
}

impl ProvisioningContext {
    /// Create a new provisioning context
    pub fn new(target_device: &ConnectedDevice) -> Result<Self> {
        let auth = crate::resolver::resolve_apple_auth(Some(AppleChannel::Ios), AppleNeed::Auth)?;

        let udid = target_device
            .udid()
            .ok_or_else(|| anyhow!("Device UDID not available"))?
            .to_string();

        let name = target_device.name().unwrap_or("iOS Device").to_string();

        Ok(Self {
            auth,
            target_device_udid: udid,
            target_device_name: name,
        })
    }

    /// Create from a device UDID
    #[allow(dead_code)]
    pub fn from_udid(udid: &str) -> Result<Self> {
        let device = DeviceCtl::get_device(udid)?;
        Self::new(&device)
    }

    fn for_app_store() -> Result<Self> {
        let auth = crate::resolver::resolve_apple_auth(Some(AppleChannel::Ios), AppleNeed::Auth)?;
        Ok(Self {
            auth,
            target_device_udid: String::new(),
            target_device_name: String::new(),
        })
    }

    /// Run the complete provisioning workflow
    ///
    /// Returns the provisioning result needed for signing.
    pub fn provision(&self, original_bundle_id: &str) -> Result<ProvisioningResult> {
        println!("{}", "Starting provisioning workflow...".cyan());

        match self.auth.auth.clone() {
            AuthCredentials::AppleId {
                adsid,
                app_token,
                team_id,
                ..
            } => self.provision_with_apple_id(&adsid, &app_token, &team_id, original_bundle_id),
            AuthCredentials::AppStoreConnect {
                key_id,
                issuer_id,
                private_key_pem,
                team_id,
                cached_signing_identity,
                ..
            } => self.provision_with_asc(
                &key_id,
                &issuer_id,
                &private_key_pem,
                &team_id,
                cached_signing_identity,
                original_bundle_id,
            ),
        }
    }

    /// Fallback when Apple refuses the provisioning API (an unaccepted Program
    /// License Agreement, or a 401/403 on one endpoint). If a
    /// still-valid provisioning profile for this device already exists on disk and
    /// a signing identity is cached, reuse them to sign without touching the API.
    /// Returns `None` when no reusable profile or cached identity is available.
    fn reuse_existing_profile(
        &self,
        app_path: &Path,
        original_bundle_id: &str,
    ) -> Result<Option<ProvisioningResult>> {
        // Signing without the API requires a cached certificate + key.
        let cached = match &self.auth.auth {
            AuthCredentials::AppStoreConnect {
                cached_signing_identity: Some(identity),
                ..
            } => identity.clone(),
            _ => return Ok(None),
        };

        let Some(profile_data) =
            find_reusable_profile(app_path, &self.target_device_udid, original_bundle_id)
        else {
            return Ok(None);
        };

        let entitlements = extract_entitlements_from_profile(&profile_data)?;
        let cert_data = base64_decode(&cached.cert_data_b64)?;

        Ok(Some(ProvisioningResult {
            signing_identity: cached.signing_identity,
            profile_data,
            bundle_id: original_bundle_id.to_string(),
            entitlements,
            identity_material: Some(IdentityMaterial {
                cert_data,
                private_key: cached.private_key,
            }),
        }))
    }

    /// Provision using Apple ID (free or paid account via GrandSlam)
    fn provision_with_apple_id(
        &self,
        adsid: &str,
        app_token: &str,
        team_id: &str,
        original_bundle_id: &str,
    ) -> Result<ProvisioningResult> {
        // Get fresh anisette data
        let mut anisette_provider = super::anisette::OmnisetteProvider::new();
        let anisette = anisette_provider.fetch_anisette_data()?;
        let device_info = DeviceInfo::for_anisette(&anisette);

        // Determine whether the selected team is free (Personal Team) or paid.
        // Default to paid if the team cannot be found, since bundle-id rewriting is only
        // required for free teams and can be disruptive for paid teams.
        let teams = developer_services::list_teams(adsid, app_token, &device_info, &anisette)?;
        let is_free_team = teams
            .iter()
            .find(|t| t.id == team_id)
            .map(|t| t.is_free())
            .unwrap_or(false);

        let client =
            DeveloperServicesClient::new(adsid, app_token, team_id, &device_info, &anisette);

        // 1. Register device
        println!("{}", "Step 1/4: Registering device...".cyan());
        self.ensure_device_registered(&client)?;

        // 2. Ensure certificate
        println!("{}", "Step 2/4: Ensuring certificate...".cyan());
        let (cert_id, signing_identity, identity_material) =
            self.ensure_certificate(&client, is_free_team)?;

        // 3. Ensure App ID
        println!("{}", "Step 3/4: Ensuring App ID...".cyan());
        let (app_id_id, new_bundle_id) =
            self.ensure_app_id(&client, original_bundle_id, team_id, is_free_team)?;

        // 4. Create provisioning profile
        println!("{}", "Step 4/4: Creating provisioning profile...".cyan());
        let profile_data = self.create_profile(
            &client,
            &app_id_id,
            &cert_id,
            &signing_identity,
            &new_bundle_id,
            is_free_team,
        )?;

        // Extract entitlements
        let entitlements = extract_entitlements_from_profile(&profile_data)?;

        println!("  {} Provisioning complete", "✓".green());

        Ok(ProvisioningResult {
            signing_identity,
            profile_data,
            bundle_id: new_bundle_id,
            entitlements,
            identity_material,
        })
    }

    /// Provision using App Store Connect API (paid accounts only)
    fn provision_with_asc(
        &self,
        key_id: &str,
        issuer_id: &str,
        private_key_pem: &str,
        team_id: &str,
        cached_signing_identity: Option<CachedSigningIdentity>,
        original_bundle_id: &str,
    ) -> Result<ProvisioningResult> {
        let client = AppStoreConnectClient::new(key_id, issuer_id, private_key_pem, team_id)?;

        // 1. Register device
        println!("{}", "Step 1/4: Registering device...".cyan());
        self.ensure_device_registered_asc(&client)?;

        // 2. Ensure certificate
        println!("{}", "Step 2/4: Ensuring certificate...".cyan());
        let (cert_id, signing_identity, identity_material) =
            self.ensure_certificate_asc(&client, key_id, team_id, cached_signing_identity)?;

        // 3. Ensure Bundle ID
        println!("{}", "Step 3/4: Ensuring Bundle ID...".cyan());
        let bundle_id_record = self.ensure_bundle_id_asc(&client, original_bundle_id)?;

        // 4. Create provisioning profile
        println!("{}", "Step 4/4: Creating provisioning profile...".cyan());
        let profile_data = self.create_profile_asc(
            &client,
            &bundle_id_record.id,
            original_bundle_id,
            &cert_id,
            &signing_identity,
        )?;

        // Extract entitlements
        let entitlements = extract_entitlements_from_profile(&profile_data)?;

        println!("  {} Provisioning complete", "✓".green());

        Ok(ProvisioningResult {
            signing_identity,
            profile_data,
            bundle_id: original_bundle_id.to_string(),
            entitlements,
            identity_material,
        })
    }

    fn provision_app_store(&self, original_bundle_id: &str) -> Result<ProvisioningResult> {
        match self.auth.auth.clone() {
            AuthCredentials::AppStoreConnect {
                key_id,
                issuer_id,
                private_key_pem,
                team_id,
                cached_distribution_identity,
                ..
            } => self.provision_app_store_with_asc(
                &key_id,
                &issuer_id,
                &private_key_pem,
                &team_id,
                cached_distribution_identity,
                original_bundle_id,
            ),
            AuthCredentials::AppleId {
                adsid,
                app_token,
                team_id,
                ..
            } => self.provision_app_store_with_apple_id(
                &adsid,
                &app_token,
                &team_id,
                original_bundle_id,
            ),
        }
    }

    /// App Store signing with the Apple ID session Xcode uses.
    ///
    /// Account Holder and Admin can create the distribution certificate and
    /// store profile. Other roles reuse a distribution identity already in the
    /// login keychain when the portal still lists that certificate.
    fn provision_app_store_with_apple_id(
        &self,
        adsid: &str,
        app_token: &str,
        team_id: &str,
        original_bundle_id: &str,
    ) -> Result<ProvisioningResult> {
        let mut anisette_provider = super::anisette::OmnisetteProvider::new();
        let anisette = anisette_provider.fetch_anisette_data()?;
        let device_info = DeviceInfo::for_anisette(&anisette);

        let teams = developer_services::list_teams(adsid, app_token, &device_info, &anisette)?;
        let is_free_team = teams
            .iter()
            .find(|t| t.id == team_id)
            .map(|t| t.is_free())
            .unwrap_or(false);
        if is_free_team {
            bail!(
                "App Store IPA signing needs a paid Apple Developer Program team. \
                 This Apple ID's selected team is a Personal Team, which only issues \
                 device development profiles."
            );
        }

        let client =
            DeveloperServicesClient::new(adsid, app_token, team_id, &device_info, &anisette);

        println!(
            "{}",
            "Step 1/3: Ensuring distribution certificate...".cyan()
        );
        let (cert_id, signing_identity, identity_material) =
            self.ensure_distribution_certificate_apple_id(&client, team_id)?;

        println!("{}", "Step 2/3: Ensuring App ID...".cyan());
        let (app_id_id, _) = self.ensure_app_id(&client, original_bundle_id, team_id, false)?;

        println!(
            "{}",
            "Step 3/3: Creating App Store provisioning profile...".cyan()
        );
        let profile_data = self.create_store_profile_apple_id(
            &client,
            &app_id_id,
            original_bundle_id,
            &cert_id,
            &signing_identity,
        )?;

        let entitlements = extract_entitlements_from_profile(&profile_data)?;
        println!("  {} App Store provisioning complete", "✓".green());

        Ok(ProvisioningResult {
            signing_identity,
            profile_data,
            bundle_id: original_bundle_id.to_string(),
            entitlements,
            identity_material,
        })
    }

    fn provision_app_store_with_asc(
        &self,
        key_id: &str,
        issuer_id: &str,
        private_key_pem: &str,
        team_id: &str,
        cached_distribution_identity: Option<CachedSigningIdentity>,
        original_bundle_id: &str,
    ) -> Result<ProvisioningResult> {
        let client = AppStoreConnectClient::new(key_id, issuer_id, private_key_pem, team_id)?;

        println!(
            "{}",
            "Step 1/3: Ensuring distribution certificate...".cyan()
        );
        let (cert_id, signing_identity, identity_material) = self
            .ensure_distribution_certificate_asc(&client, team_id, cached_distribution_identity)?;

        println!("{}", "Step 2/3: Ensuring Bundle ID...".cyan());
        let bundle_id_record = self.ensure_bundle_id_asc(&client, original_bundle_id)?;

        println!(
            "{}",
            "Step 3/3: Creating App Store provisioning profile...".cyan()
        );
        let profile_data = self.create_store_profile_asc(
            &client,
            &bundle_id_record.id,
            original_bundle_id,
            &cert_id,
            &signing_identity,
        )?;

        let entitlements = extract_entitlements_from_profile(&profile_data)?;
        println!("  {} App Store provisioning complete", "✓".green());

        Ok(ProvisioningResult {
            signing_identity,
            profile_data,
            bundle_id: original_bundle_id.to_string(),
            entitlements,
            identity_material,
        })
    }

    fn ensure_device_registered(&self, client: &DeveloperServicesClient) -> Result<()> {
        // Check if device is already registered
        let devices = client.list_devices()?;
        let already_registered = devices.iter().any(|d| d.udid == self.target_device_udid);

        if already_registered {
            println!("  {} Device already registered", "✓".green());
            return Ok(());
        }

        // Register the device
        client.add_device(&self.target_device_udid, &self.target_device_name)?;
        println!(
            "  {} Device registered: {}",
            "✓".green(),
            self.target_device_name
        );
        Ok(())
    }

    /// Returns (cert_id, SHA-1 fingerprint, optional identity material).
    fn ensure_certificate(
        &self,
        client: &DeveloperServicesClient,
        is_free_team: bool,
    ) -> Result<(String, String, Option<IdentityMaterial>)> {
        // For free teams (Personal Team), Apple typically allows only one iOS Development
        // certificate at a time. Creating a new one often fails with 7460, so try to reuse
        // an existing Keychain identity first.
        if is_free_team && let Some(existing) = Self::try_match_existing_certificate(client)? {
            println!("  {} Using existing certificate from Keychain", "✓".green());
            return Ok((existing.0, existing.1, None));
        }

        // Otherwise, try to create a fresh certificate (best for non-interactive signing).
        println!("  Creating new development certificate...");

        // Generate CSR
        let (csr_content, private_key) = generate_csr("LingXia Development")?;

        match client.submit_development_csr(&csr_content) {
            Ok(new_cert) => {
                // Decode certificate content (DER)
                let cert_content = new_cert
                    .certificate_content
                    .as_ref()
                    .ok_or_else(|| anyhow!("No certificate content in response"))?;

                let cert_data = base64_decode(cert_content)?;
                let sha1 = sha1_hex_upper(&cert_data);

                println!("  {} Created new certificate", "✓".green());
                Ok((
                    new_cert.id,
                    sha1,
                    Some(IdentityMaterial {
                        cert_data,
                        private_key,
                    }),
                ))
            }
            Err(e) => {
                let msg = e.to_string();
                if !msg.contains("failed (7460)") {
                    return Err(e);
                }

                println!(
                    "  {} Apple portal refused a new certificate (7460), trying to reuse an existing one from Keychain...",
                    "!".yellow()
                );

                if let Some(existing) = Self::try_match_existing_certificate(client)? {
                    println!("  {} Using existing certificate from Keychain", "✓".green());
                    return Ok((existing.0, existing.1, None));
                }

                Err(anyhow!(
                    "Unable to create a new iOS Development certificate (7460) and could not match an existing portal certificate to a Keychain identity.\n\
Tip: Open Xcode → Settings/Preferences → Accounts → Manage Certificates and remove/revoke the existing iOS Development certificate or clear any pending request, then retry.\n\
Tip: Ensure your login keychain contains an \"Apple Development\" identity for team {}.",
                    client.team_id
                ))
            }
        }
    }

    fn try_match_existing_certificate(
        client: &DeveloperServicesClient,
    ) -> Result<Option<(String, String)>> {
        let certs = client
            .list_certificates()
            .context("Failed to list existing certificates")?;

        let mut cert_id_by_sha1: HashMap<String, String> = HashMap::new();
        for cert in &certs {
            let Some(ref cert_content) = cert.certificate_content else {
                continue;
            };
            let der = match base64_decode(cert_content) {
                Ok(d) => d,
                Err(_) => continue,
            };
            cert_id_by_sha1.insert(sha1_hex_upper(&der), cert.id.clone());
        }

        let keychain = KeychainManager::new();
        let identities = keychain
            .list_identities()
            .context("Failed to list code signing identities from Keychain")?;

        // Best-effort: match Keychain identity SHA-1 to a portal certificate SHA-1.
        let mut matched: Option<(String, String)> = None; // (cert_id, identity_sha1)

        for identity in identities.iter().filter(|id| id.is_development()) {
            let sha1 = identity.sha1.to_ascii_uppercase();
            if let Some(cert_id) = cert_id_by_sha1.get(&sha1) {
                let prefer = identity.team_id() == Some(client.team_id);
                if matched.is_none() || prefer {
                    matched = Some((cert_id.clone(), sha1));
                    if prefer {
                        break;
                    }
                }
            }
        }

        if matched.is_some() {
            return Ok(matched);
        }

        // Heuristic fallback: if the portal only shows one dev cert and the keychain has a
        // single dev identity for this team, assume they correspond.
        if cert_id_by_sha1.is_empty() && certs.len() == 1 {
            let mut team_identities = identities
                .iter()
                .filter(|id| id.is_development())
                .filter(|id| id.team_id() == Some(client.team_id));

            if let (Some(identity), None) = (team_identities.next(), team_identities.next()) {
                println!(
                    "  {} Portal did not include certificate content; assuming the only dev certificate matches the only Keychain identity for team {}",
                    "!".yellow(),
                    client.team_id
                );
                return Ok(Some((
                    certs[0].id.clone(),
                    identity.sha1.to_ascii_uppercase(),
                )));
            }
        }

        Ok(None)
    }

    /// Returns (cert_id, SHA-1 fingerprint, optional identity material).
    ///
    /// Material is present when LingXia holds the private key. It is absent when
    /// the login keychain already has the matching distribution identity.
    fn ensure_distribution_certificate_apple_id(
        &self,
        client: &DeveloperServicesClient,
        team_id: &str,
    ) -> Result<(String, String, Option<IdentityMaterial>)> {
        let portal_certs = client
            .list_distribution_certificates()
            .context("Failed to list distribution certificates")?;

        let wallet = Wallet::open()?;
        if let Some(cached) = wallet.load_apple_distribution(team_id)? {
            if cached_distribution_matches(&portal_certs, &cached) {
                let cert_data = base64_decode(&cached.cert_data_b64)?;
                println!("  {} Reusing cached distribution certificate", "✓".green());
                return Ok((
                    cached.cert_id,
                    cached.signing_identity,
                    Some(IdentityMaterial {
                        cert_data,
                        private_key: cached.private_key,
                    }),
                ));
            }
            println!(
                "  {} Cached distribution certificate is no longer on the team",
                "!".yellow()
            );
            wallet.save_apple_distribution(team_id, None)?;
        }

        let identities = KeychainManager::new()
            .list_identities()
            .context("Failed to list code signing identities from Keychain")?;
        if let Some((cert_id, sha1)) =
            match_ios_distribution_identity(team_id, &portal_certs, &identities)
        {
            println!(
                "  {} Using existing distribution certificate from Keychain",
                "✓".green()
            );
            return Ok((cert_id, sha1, None));
        }

        println!("  Creating new distribution certificate...");
        let (csr_content, private_key) = generate_csr("LingXia Distribution")?;
        let new_cert = client.submit_distribution_csr(&csr_content).context(
            "Failed to create a distribution certificate. Account Holder or Admin can create one. \
             If the team already has its distribution certificates, revoke an unused one, or install \
             that certificate's private key in the login keychain (Xcode uses the same identity).",
        )?;
        let cert_content = new_cert
            .certificate_content
            .as_ref()
            .ok_or_else(|| anyhow!("No certificate content"))?;
        let cert_data = base64_decode(cert_content)?;
        let sha1 = sha1_hex_upper(&cert_data);
        let result = (
            new_cert.id,
            sha1,
            Some(IdentityMaterial {
                cert_data,
                private_key,
            }),
        );
        self.cache_created_distribution_identity(team_id, &result)?;
        println!("  {} Created distribution certificate", "✓".green());
        Ok(result)
    }

    fn ensure_app_id(
        &self,
        client: &DeveloperServicesClient,
        original_bundle_id: &str,
        team_id: &str,
        is_free_team: bool,
    ) -> Result<(String, String)> {
        let team_bundle_id = super::signer::generate_new_bundle_id(original_bundle_id, team_id);
        // Free accounts always need an identifier of their own.
        let wanted = if is_free_team {
            &team_bundle_id
        } else {
            original_bundle_id
        };

        // Check if App ID already exists
        let app_ids = client.list_app_ids()?;
        let existing = |id: &str| app_ids.iter().find(|a| a.identifier == id);
        if let Some(found) = existing(wanted) {
            println!("  {} Using existing App ID: {}", "✓".green(), wanted);
            return Ok((found.id.clone(), wanted.to_string()));
        }

        // Create new App ID
        let app_name = format!(
            "LingXia {}",
            original_bundle_id.split('.').next_back().unwrap_or("App")
        );
        let (bundle_id, app_id) = match client.add_app_id(wanted, &app_name) {
            Ok(app_id) => (wanted.to_string(), app_id),
            // Another team owns it, as with a downloaded dev app: sign under this team's own.
            Err(err) if !is_free_team && is_identifier_taken(&err) => {
                println!(
                    "  {} {wanted} belongs to another team; installing as {team_bundle_id}",
                    "•".yellow()
                );
                if let Some(found) = existing(&team_bundle_id) {
                    return Ok((found.id.clone(), team_bundle_id));
                }
                let app_id = client.add_app_id(&team_bundle_id, &app_name)?;
                (team_bundle_id, app_id)
            }
            Err(err) => return Err(err),
        };
        println!("  {} Created App ID: {}", "✓".green(), bundle_id);
        Ok((app_id.id, bundle_id))
    }

    fn create_profile(
        &self,
        client: &DeveloperServicesClient,
        app_id_id: &str,
        cert_id: &str,
        signing_identity: &str,
        bundle_id: &str,
        cleanup_existing: bool,
    ) -> Result<Vec<u8>> {
        // Include only the target device in the profile.
        let devices = client.list_devices()?;
        let target_device_id = devices
            .iter()
            .find(|d| d.udid == self.target_device_udid)
            .map(|d| d.id.clone())
            .ok_or_else(|| anyhow!("Device not found on portal: {}", self.target_device_udid))?;

        let prefix = profile_name_prefix(bundle_id);
        let profiles = client.list_provisioning_profiles()?;

        if let Some(existing) = select_reusable_dev_profile_by_prefix(
            profiles.iter().map(|p| (p.id.as_str(), p.name.as_str())),
            &prefix,
        ) {
            match client.download_provisioning_profile(existing.profile_id) {
                Ok(profile_data)
                    if profile_includes_signing_identity(&profile_data, signing_identity)?
                        && profile_matches_bundle_id(&profile_data, bundle_id)? =>
                {
                    println!(
                        "  {} Reusing provisioning profile: {}",
                        "✓".green(),
                        existing.profile_name
                    );
                    return Ok(profile_data);
                }
                Ok(_) => println!(
                    "  {} Reusable profile {} does not match the current app and signing certificate, creating a new one",
                    "!".yellow(),
                    existing.profile_name
                ),
                Err(err) => println!(
                    "  {} Failed to download reusable profile {}, creating a new one: {}",
                    "!".yellow(),
                    existing.profile_name,
                    err
                ),
            }
        }

        // Free teams have tight limits; remove stale LingXia-managed profiles before creating.
        if cleanup_existing {
            for profile in &profiles {
                if !profile.name.starts_with(&prefix) {
                    continue;
                }
                match client.delete_provisioning_profile(&profile.id) {
                    Ok(_) => println!(
                        "  {} Deleted stale provisioning profile: {}",
                        "✓".green(),
                        profile.name
                    ),
                    Err(err) => println!(
                        "  {} Failed to delete stale profile {}: {}",
                        "!".yellow(),
                        profile.name,
                        err
                    ),
                }
            }
        }

        let device_ids = [target_device_id.as_str()];
        for attempt in 0..2 {
            let profile_name = build_profile_name(bundle_id);
            match client.create_provisioning_profile(
                &profile_name,
                app_id_id,
                &[cert_id],
                &device_ids,
                developer_services::ProvisioningProfileKind::Development,
            ) {
                Ok(profile) => {
                    // Download the profile
                    let profile_data = client.download_provisioning_profile(&profile.id)?;
                    println!(
                        "  {} Created provisioning profile: {}",
                        "✓".green(),
                        profile_name
                    );
                    return Ok(profile_data);
                }
                Err(err) if attempt == 0 && is_profile_create_conflict(&err) => {
                    println!(
                        "  {} Profile name conflict while creating profile, retrying...",
                        "!".yellow()
                    );
                    continue;
                }
                Err(err) => return Err(err),
            }
        }

        unreachable!("profile creation loop should always return")
    }

    fn create_store_profile_apple_id(
        &self,
        client: &DeveloperServicesClient,
        app_id_id: &str,
        bundle_identifier: &str,
        cert_id: &str,
        signing_identity: &str,
    ) -> Result<Vec<u8>> {
        let prefix = store_profile_name_prefix(bundle_identifier);
        let profiles = client.list_provisioning_profiles()?;
        if let Some(existing) = select_reusable_dev_profile_by_prefix(
            profiles.iter().map(|p| (p.id.as_str(), p.name.as_str())),
            &prefix,
        ) {
            match client.download_provisioning_profile(existing.profile_id) {
                Ok(profile_data)
                    if profile_includes_signing_identity(&profile_data, signing_identity)?
                        && profile_matches_bundle_id(&profile_data, bundle_identifier)? =>
                {
                    println!(
                        "  {} Reusing App Store profile: {}",
                        "✓".green(),
                        existing.profile_name
                    );
                    return Ok(profile_data);
                }
                Ok(_) => println!(
                    "  {} Reusable App Store profile {} does not match, creating a new one",
                    "!".yellow(),
                    existing.profile_name
                ),
                Err(err) => println!(
                    "  {} Failed to download App Store profile {}, creating a new one: {}",
                    "!".yellow(),
                    existing.profile_name,
                    err
                ),
            }
        }

        for profile in profiles
            .iter()
            .filter(|profile| !profile.name.starts_with(&prefix))
            .filter(|profile| is_distribution_profile_type(profile.profile_type.as_deref()))
        {
            match client.download_provisioning_profile(&profile.id) {
                Ok(profile_data)
                    if store_profile_matches(
                        &profile_data,
                        signing_identity,
                        bundle_identifier,
                    )? =>
                {
                    println!(
                        "  {} Reusing App Store profile: {}",
                        "✓".green(),
                        profile.name
                    );
                    return Ok(profile_data);
                }
                Ok(_) => {}
                Err(err) => println!(
                    "  {} Failed to download profile {}: {}",
                    "!".yellow(),
                    profile.name,
                    err
                ),
            }
        }

        let profile_name = format!(
            "{}{}-{}",
            prefix,
            chrono::Utc::now().timestamp_millis(),
            std::process::id()
        );
        let profile = client.create_provisioning_profile(
            &profile_name,
            app_id_id,
            &[cert_id],
            &[],
            developer_services::ProvisioningProfileKind::AppStore,
        )?;
        let profile_data = client.download_provisioning_profile(&profile.id)?;
        println!(
            "  {} Created App Store profile: {}",
            "✓".green(),
            profile_name
        );
        Ok(profile_data)
    }

    fn ensure_device_registered_asc(&self, client: &AppStoreConnectClient) -> Result<()> {
        let devices = client.list_devices()?;
        let already_registered = devices
            .iter()
            .any(|d| d.attributes.udid.as_deref() == Some(&self.target_device_udid));

        if already_registered {
            println!("  {} Device already registered", "✓".green());
            return Ok(());
        }

        client.register_device(
            &self.target_device_name,
            &self.target_device_udid,
            super::asc::DevicePlatform::Ios,
        )?;
        println!(
            "  {} Device registered: {}",
            "✓".green(),
            self.target_device_name
        );
        Ok(())
    }

    fn ensure_certificate_asc(
        &self,
        client: &AppStoreConnectClient,
        key_id: &str,
        team_id: &str,
        cached_signing_identity: Option<CachedSigningIdentity>,
    ) -> Result<(String, String, Option<IdentityMaterial>)> {
        if let Some(cached) = cached_signing_identity {
            if self.validate_cached_api_signing_identity(client, &cached)? {
                let cert_data = base64_decode(&cached.cert_data_b64)?;
                println!("  {} Reusing cached signing certificate", "✓".green());
                return Ok((
                    cached.cert_id,
                    cached.signing_identity,
                    Some(IdentityMaterial {
                        cert_data,
                        private_key: cached.private_key,
                    }),
                ));
            }

            println!(
                "  {} Cached signing certificate is stale, creating a new one...",
                "!".yellow()
            );
            self.update_cached_api_signing_identity(key_id, team_id, None)?;
        }

        println!("  Creating new development certificate...");
        let (csr_content, private_key) = generate_csr("LingXia Development")?;

        match self.create_certificate_asc(client, &csr_content, private_key) {
            Ok(result) => {
                self.cache_created_api_signing_identity(key_id, team_id, &result)?;
                println!("  {} Created new certificate", "✓".green());
                Ok(result)
            }
            Err(e) => {
                if !is_asc_existing_cert_conflict(&e) {
                    return Err(e);
                }

                let deleted = self.cleanup_api_generated_dev_certs_asc(client)?;
                if deleted > 0 {
                    println!(
                        "  {} Removed {deleted} API-generated iOS Development certificate(s), retrying...",
                        "!".yellow()
                    );
                    let (retry_csr, retry_key) = generate_csr("LingXia Development")?;
                    let retry = self.create_certificate_asc(client, &retry_csr, retry_key)?;
                    self.cache_created_api_signing_identity(key_id, team_id, &retry)?;
                    println!("  {} Created new certificate", "✓".green());
                    return Ok(retry);
                }

                Err(anyhow!(
                    "Unable to create a new iOS Development certificate because one already exists (or a request is pending), and no reusable cached signing identity is available.\n\
Tip: Revoke the existing iOS Development certificate in Apple Developer portal, then rerun install once so LingXia can create and cache a signing certificate."
                ))
            }
        }
    }

    fn create_certificate_asc(
        &self,
        client: &AppStoreConnectClient,
        csr_content: &str,
        private_key: String,
    ) -> Result<(String, String, Option<IdentityMaterial>)> {
        let new_cert =
            client.create_certificate(csr_content, super::asc::CertificateType::IosDevelopment)?;
        let cert_content = new_cert
            .attributes
            .certificate_content
            .as_ref()
            .ok_or_else(|| anyhow!("No certificate content"))?;

        let cert_data = base64_decode(cert_content)?;
        let sha1 = sha1_hex_upper(&cert_data);

        Ok((
            new_cert.id,
            sha1,
            Some(IdentityMaterial {
                cert_data,
                private_key,
            }),
        ))
    }

    fn ensure_distribution_certificate_asc(
        &self,
        client: &AppStoreConnectClient,
        team_id: &str,
        cached_distribution_identity: Option<CachedSigningIdentity>,
    ) -> Result<(String, String, Option<IdentityMaterial>)> {
        let wallet = Wallet::open()?;
        let cached_distribution_identity = wallet
            .load_apple_distribution(team_id)?
            .or(cached_distribution_identity);
        if let Some(cached) = cached_distribution_identity {
            if self.validate_cached_distribution_identity(client, &cached)? {
                wallet.save_apple_distribution(team_id, Some(&cached))?;
                let cert_data = base64_decode(&cached.cert_data_b64)?;
                println!("  {} Reusing cached distribution certificate", "✓".green());
                return Ok((
                    cached.cert_id,
                    cached.signing_identity,
                    Some(IdentityMaterial {
                        cert_data,
                        private_key: cached.private_key,
                    }),
                ));
            }
            println!(
                "  {} Cached distribution certificate is stale, creating a new one...",
                "!".yellow()
            );
            wallet.save_apple_distribution(team_id, None)?;
        }

        println!("  Creating new iOS Distribution certificate...");
        let (csr_content, private_key) = generate_csr("LingXia Distribution")?;
        let new_cert = client
            .create_certificate(&csr_content, super::asc::CertificateType::IosDistribution)
            .context(
                "Failed to create an iOS Distribution certificate. If the account already \
                 has two, revoke an unused one in App Store Connect or export the existing \
                 cert's private key — LingXia can only sign an IPA with a cert it created.",
            )?;
        let cert_content = new_cert
            .attributes
            .certificate_content
            .as_ref()
            .ok_or_else(|| anyhow!("No certificate content"))?;
        let cert_data = base64_decode(cert_content)?;
        let sha1 = sha1_hex_upper(&cert_data);
        let result = (
            new_cert.id,
            sha1,
            Some(IdentityMaterial {
                cert_data,
                private_key,
            }),
        );
        self.cache_created_distribution_identity(team_id, &result)?;
        println!("  {} Created distribution certificate", "✓".green());
        Ok(result)
    }

    fn cache_created_distribution_identity(
        &self,
        team_id: &str,
        cert: &(String, String, Option<IdentityMaterial>),
    ) -> Result<()> {
        let Some(material) = &cert.2 else {
            return Ok(());
        };
        let cache = CachedSigningIdentity {
            cert_id: cert.0.clone(),
            signing_identity: cert.1.clone(),
            cert_data_b64: base64_encode(&material.cert_data),
            private_key: material.private_key.clone(),
        };
        Wallet::open()?.save_apple_distribution(team_id, Some(&cache))
    }

    fn validate_cached_distribution_identity(
        &self,
        client: &AppStoreConnectClient,
        cache: &CachedSigningIdentity,
    ) -> Result<bool> {
        let certs = client
            .list_certificates()
            .context("Failed to validate cached distribution certificate")?;
        let Some(cert) = certs.into_iter().find(|c| c.id == cache.cert_id) else {
            return Ok(false);
        };
        let kind = cert.attributes.certificate_type.as_deref().unwrap_or("");
        if kind != "IOS_DISTRIBUTION" && kind != "APPLE_DISTRIBUTION" {
            return Ok(false);
        }
        if let Some(cert_content) = cert.attributes.certificate_content.as_deref() {
            let cert_data = base64_decode(cert_content)?;
            if sha1_hex_upper(&cert_data) != cache.signing_identity {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn cache_created_api_signing_identity(
        &self,
        key_id: &str,
        team_id: &str,
        cert: &(String, String, Option<IdentityMaterial>),
    ) -> Result<()> {
        let Some(material) = &cert.2 else {
            return Ok(());
        };

        let cache = CachedSigningIdentity {
            cert_id: cert.0.clone(),
            signing_identity: cert.1.clone(),
            cert_data_b64: base64_encode(&material.cert_data),
            private_key: material.private_key.clone(),
        };
        self.update_cached_api_signing_identity(key_id, team_id, Some(cache))
    }

    fn cleanup_api_generated_dev_certs_asc(&self, client: &AppStoreConnectClient) -> Result<usize> {
        let certs = client
            .list_certificates()
            .context("Failed to list certificates for recovery")?;

        let mut deleted = 0usize;
        for cert in certs {
            if cert.attributes.certificate_type.as_deref() != Some("IOS_DEVELOPMENT") {
                continue;
            }

            let name = cert.attributes.name.as_deref().unwrap_or_default();
            let display = cert.attributes.display_name.as_deref().unwrap_or_default();
            let lower_name = name.to_ascii_lowercase();
            let lower_display = display.to_ascii_lowercase();
            let is_api_generated =
                lower_name.contains("created via api") || lower_display.contains("created via api");
            if !is_api_generated {
                continue;
            }

            if client.delete_certificate(&cert.id).is_ok() {
                deleted += 1;
            }
        }

        Ok(deleted)
    }

    fn validate_cached_api_signing_identity(
        &self,
        client: &AppStoreConnectClient,
        cache: &CachedSigningIdentity,
    ) -> Result<bool> {
        let certs = client
            .list_certificates()
            .context("Failed to validate cached certificate against App Store Connect")?;

        let Some(cert) = certs.into_iter().find(|c| c.id == cache.cert_id) else {
            return Ok(false);
        };

        if cert.attributes.certificate_type.as_deref() != Some("IOS_DEVELOPMENT") {
            return Ok(false);
        }

        if let Some(cert_content) = cert.attributes.certificate_content.as_deref() {
            let cert_data = base64_decode(cert_content)?;
            let sha1 = sha1_hex_upper(&cert_data);
            if sha1 != cache.signing_identity {
                return Ok(false);
            }
        }

        Ok(true)
    }

    fn update_cached_api_signing_identity(
        &self,
        key_id: &str,
        team_id: &str,
        cache: Option<CachedSigningIdentity>,
    ) -> Result<()> {
        // Env-provided credentials have no persistent slot to update.
        if self.auth.source != AuthSource::Wallet {
            return Ok(());
        }
        let wallet = Wallet::open()?;
        let Some(mut creds) = wallet.load_apple_asc(team_id)? else {
            return Ok(());
        };

        let mut changed = false;
        if let AuthCredentials::AppStoreConnect {
            key_id: stored_key_id,
            team_id: stored_team_id,
            cached_signing_identity,
            ..
        } = &mut creds
            && stored_key_id == key_id
            && stored_team_id == team_id
        {
            *cached_signing_identity = cache;
            changed = true;
        }

        if changed {
            wallet.save_apple_auth(&creds)?;
        }

        Ok(())
    }

    fn ensure_bundle_id_asc(
        &self,
        client: &AppStoreConnectClient,
        bundle_id: &str,
    ) -> Result<super::asc::BundleId> {
        // Check if exists
        if let Some(existing) = client.find_bundle_id(bundle_id)? {
            println!("  {} Using existing Bundle ID: {}", "✓".green(), bundle_id);
            return Ok(existing);
        }

        // Create new
        let name = bundle_id.replace('.', " ");
        let bundle = match client.create_bundle_id(
            bundle_id,
            &name,
            super::asc::BundleIdPlatform::Ios,
        ) {
            Ok(bundle) => bundle,
            Err(e) => {
                if is_asc_bundle_id_create_forbidden(&e) {
                    return Err(anyhow!(
                        "App Store Connect API key is not allowed to create Bundle IDs.\n\
The Bundle ID '{bundle_id}' does not exist yet.\n\
Fix options:\n\
1) Ask a Team Admin to grant this API key access for Certificates/Identifiers/Profiles operations.\n\
2) Create Bundle ID '{bundle_id}' manually in Apple Developer portal, then retry.\n\
3) Use 'lingxia account login apple -m password' and run install again."
                    ));
                }
                if is_identifier_taken(&e) {
                    return Err(anyhow!(
                        "Bundle ID '{bundle_id}' belongs to another Apple team. To install someone \
else's app, such as the LingXia dev app, sign in with \
'lingxia account login apple -m password': it then gets an ID of your own team."
                    ));
                }
                return Err(e);
            }
        };
        println!("  {} Created Bundle ID: {}", "✓".green(), bundle_id);
        Ok(bundle)
    }

    fn create_profile_asc(
        &self,
        client: &AppStoreConnectClient,
        bundle_id_id: &str,
        bundle_identifier: &str,
        cert_id: &str,
        signing_identity: &str,
    ) -> Result<Vec<u8>> {
        // Include only the target device.
        let devices = client.list_devices()?;
        let target_device_id = devices
            .iter()
            .find(|d| d.attributes.udid.as_deref() == Some(self.target_device_udid.as_str()))
            .map(|d| d.id.clone())
            .ok_or_else(|| {
                anyhow!(
                    "Device not found on App Store Connect: {}",
                    self.target_device_udid
                )
            })?;

        let prefix = profile_name_prefix(bundle_identifier);
        let profiles = client.list_profiles()?;
        if let Some(existing) = select_reusable_dev_profile_by_prefix(
            profiles
                .iter()
                .map(|p| (p.id.as_str(), p.attributes.name.as_deref().unwrap_or(""))),
            &prefix,
        ) {
            match client.download_profile(existing.profile_id) {
                Ok(profile_data)
                    if profile_includes_signing_identity(&profile_data, signing_identity)?
                        && profile_matches_bundle_id(&profile_data, bundle_identifier)? =>
                {
                    println!(
                        "  {} Reusing provisioning profile: {}",
                        "✓".green(),
                        existing.profile_name
                    );
                    return Ok(profile_data);
                }
                Ok(_) => println!(
                    "  {} Reusable profile {} does not match the current app and signing certificate, creating a new one",
                    "!".yellow(),
                    existing.profile_name
                ),
                Err(err) => println!(
                    "  {} Failed to download reusable profile {}, creating a new one: {}",
                    "!".yellow(),
                    existing.profile_name,
                    err
                ),
            }
        }

        for attempt in 0..2 {
            let profile_name = build_profile_name(bundle_identifier);
            match client.create_profile(
                &profile_name,
                super::asc::ProfileType::IosAppDevelopment,
                bundle_id_id,
                &[cert_id.to_string()],
                std::slice::from_ref(&target_device_id),
            ) {
                Ok(profile) => {
                    // Download
                    let profile_data = client.download_profile(&profile.id)?;
                    println!(
                        "  {} Created provisioning profile: {}",
                        "✓".green(),
                        profile_name
                    );
                    return Ok(profile_data);
                }
                Err(err) if attempt == 0 && is_profile_create_conflict(&err) => {
                    // Recover from profile-limit/conflict by removing stale LingXia profiles and retrying.
                    for profile in &profiles {
                        let Some(name) = profile.attributes.name.as_deref() else {
                            continue;
                        };
                        if !name.starts_with(&prefix) {
                            continue;
                        }
                        match client.delete_profile(&profile.id) {
                            Ok(_) => println!(
                                "  {} Deleted stale provisioning profile: {}",
                                "✓".green(),
                                name
                            ),
                            Err(delete_err) => println!(
                                "  {} Failed to delete stale profile {}: {}",
                                "!".yellow(),
                                name,
                                delete_err
                            ),
                        }
                    }
                    println!(
                        "  {} Profile creation conflicted, retrying...",
                        "!".yellow()
                    );
                    continue;
                }
                Err(err) => return Err(err),
            }
        }

        unreachable!("ASC profile creation loop should always return")
    }

    fn create_store_profile_asc(
        &self,
        client: &AppStoreConnectClient,
        bundle_id_id: &str,
        bundle_identifier: &str,
        cert_id: &str,
        signing_identity: &str,
    ) -> Result<Vec<u8>> {
        let prefix = store_profile_name_prefix(bundle_identifier);
        let profiles = client.list_profiles()?;
        if let Some(existing) = select_reusable_dev_profile_by_prefix(
            profiles
                .iter()
                .map(|p| (p.id.as_str(), p.attributes.name.as_deref().unwrap_or(""))),
            &prefix,
        ) {
            match client.download_profile(existing.profile_id) {
                Ok(profile_data)
                    if profile_includes_signing_identity(&profile_data, signing_identity)?
                        && profile_matches_bundle_id(&profile_data, bundle_identifier)? =>
                {
                    println!(
                        "  {} Reusing App Store profile: {}",
                        "✓".green(),
                        existing.profile_name
                    );
                    return Ok(profile_data);
                }
                Ok(_) => println!(
                    "  {} Reusable App Store profile {} does not match, creating a new one",
                    "!".yellow(),
                    existing.profile_name
                ),
                Err(err) => println!(
                    "  {} Failed to download App Store profile {}, creating a new one: {}",
                    "!".yellow(),
                    existing.profile_name,
                    err
                ),
            }
        }

        let profile_name = format!(
            "{}{}-{}",
            prefix,
            chrono::Utc::now().timestamp_millis(),
            std::process::id()
        );
        let profile = client.create_profile(
            &profile_name,
            super::asc::ProfileType::IosAppStore,
            bundle_id_id,
            &[cert_id.to_string()],
            &[],
        )?;
        let profile_data = client.download_profile(&profile.id)?;
        println!(
            "  {} Created App Store profile: {}",
            "✓".green(),
            profile_name
        );
        Ok(profile_data)
    }
}

struct ReusableProfile<'a> {
    profile_id: &'a str,
    profile_name: &'a str,
}

fn select_reusable_dev_profile_by_prefix<'a>(
    profiles: impl Iterator<Item = (&'a str, &'a str)>,
    prefix: &str,
) -> Option<ReusableProfile<'a>> {
    profiles
        .filter(|(_, name)| name.starts_with(prefix))
        // Keep deterministic behavior by preferring lexicographically latest name.
        .max_by(|a, b| a.1.cmp(b.1))
        .map(|(profile_id, profile_name)| ReusableProfile {
            profile_id,
            profile_name,
        })
}

fn build_profile_name(bundle_id: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static PROFILE_NAME_SEQ: AtomicU64 = AtomicU64::new(0);

    let ts_ms = chrono::Utc::now().timestamp_millis();
    let seq = PROFILE_NAME_SEQ.fetch_add(1, Ordering::Relaxed);
    format!(
        "{}{}-{}-{}",
        profile_name_prefix(bundle_id),
        ts_ms,
        std::process::id(),
        seq
    )
}

fn store_profile_name_prefix(bundle_id: &str) -> String {
    profile_name_prefix(bundle_id).replacen("LingXia Dev ", "LingXia Store ", 1)
}

fn profile_name_prefix(bundle_id: &str) -> String {
    use sha1::Digest;
    let digest = sha1::Sha1::digest(bundle_id.as_bytes());
    let short = digest
        .iter()
        .take(4)
        .map(|b| format!("{:02X}", b))
        .collect::<String>();
    format!("LingXia Dev {} ", short)
}

fn profile_includes_signing_identity(profile_data: &[u8], signing_identity: &str) -> Result<bool> {
    let normalized_identity = signing_identity.trim().to_ascii_uppercase();
    if normalized_identity.is_empty() {
        return Ok(false);
    }

    let plist = decode_mobileprovision_plist(profile_data)?;
    let Some(certs) = plist
        .as_dictionary()
        .and_then(|dict| dict.get("DeveloperCertificates"))
        .and_then(plist::Value::as_array)
    else {
        return Ok(false);
    };

    for cert in certs {
        let Some(cert_data) = cert.as_data() else {
            continue;
        };
        if sha1_hex_upper(cert_data) == normalized_identity {
            return Ok(true);
        }
    }
    Ok(false)
}

fn profile_matches_bundle_id(profile_data: &[u8], bundle_id: &str) -> Result<bool> {
    let plist = decode_mobileprovision_plist(profile_data)?;
    Ok(profile_plist_matches_bundle_id(&plist, bundle_id))
}

fn profile_plist_matches_bundle_id(profile: &plist::Value, bundle_id: &str) -> bool {
    let application_id = profile
        .as_dictionary()
        .and_then(|dict| dict.get("Entitlements"))
        .and_then(plist::Value::as_dictionary)
        .and_then(|entitlements| {
            entitlements
                .get("application-identifier")
                .or_else(|| entitlements.get("com.apple.application-identifier"))
        })
        .and_then(plist::Value::as_string);
    let Some((_, profile_bundle_id)) = application_id.and_then(|value| value.split_once('.'))
    else {
        return false;
    };
    profile_bundle_id == "*"
        || profile_bundle_id == bundle_id
        || profile_bundle_id.strip_suffix(".*").is_some_and(|prefix| {
            bundle_id == prefix || bundle_id.starts_with(&format!("{prefix}."))
        })
}

fn decode_mobileprovision_plist(profile_data: &[u8]) -> Result<plist::Value> {
    super::mobileprovision::decode_plist(profile_data)
}

/// True when the error chain indicates Apple's Program License Agreement has not
/// been accepted (the provisioning API returns 403 `PLA_NOT_ACCEPTED`).
fn is_pla_blocked(err: &anyhow::Error) -> bool {
    let msg = format!("{err:#}");
    msg.contains("PLA_NOT_ACCEPTED") || msg.contains("PLA Update")
}

/// Apple rejected the request itself (401/403), which retrying will not fix.
fn is_api_refused(err: &anyhow::Error) -> bool {
    let msg = format!("{err:#}");
    msg.contains("(HTTP 401)") || msg.contains("(HTTP 403)")
}

/// Wrap a PLA-blocked error with actionable resolution steps.
fn pla_actionable_error(err: anyhow::Error) -> anyhow::Error {
    anyhow!(
        "Apple Developer Program License Agreement not accepted, and no reusable \
         provisioning profile for this device was found.\n  \
         The team's Account Holder must sign in at https://developer.apple.com/account \
         and accept the updated agreement, then re-run.\n  \
         Underlying error: {err:#}"
    )
}

/// `~/.lingxia/apple/profiles` — where successful profiles are cached for reuse.
fn profiles_cache_dir() -> Option<PathBuf> {
    Some(
        crate::state_root::lingxia_dir()
            .ok()?
            .join("apple")
            .join("profiles"),
    )
}

/// Cache a freshly minted profile (keyed by its UUID) so it can be reused if the
/// provisioning API later goes dark.
fn cache_profile_for_reuse(profile_data: &[u8]) {
    let Some(dir) = profiles_cache_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let name = decode_mobileprovision_plist(profile_data)
        .ok()
        .and_then(|p| {
            p.as_dictionary()
                .and_then(|d| d.get("UUID"))
                .and_then(|v| v.as_string())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "profile".to_string());
    let _ = std::fs::write(dir.join(format!("{name}.mobileprovision")), profile_data);
}

/// Find a still-valid provisioning profile that covers `udid`, checking the
/// lingxia cache and any sibling `.app/embedded.mobileprovision` left by previous
/// builds. Returns the raw profile bytes.
fn find_reusable_profile(app_path: &Path, udid: &str, bundle_id: &str) -> Option<Vec<u8>> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = profiles_cache_dir()
        && let Ok(entries) = std::fs::read_dir(&dir)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|x| x.to_str()) == Some("mobileprovision") {
                candidates.push(p);
            }
        }
    }
    if let Some(parent) = app_path.parent()
        && let Ok(entries) = std::fs::read_dir(parent)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|x| x.to_str()) == Some("app") {
                candidates.push(p.join("embedded.mobileprovision"));
            }
        }
    }
    candidates.into_iter().find_map(|c| {
        let data = std::fs::read(&c).ok()?;
        (profile_covers_device(&data, udid)
            && profile_matches_bundle_id(&data, bundle_id).unwrap_or(false))
        .then_some(data)
    })
}

/// True when the profile is unexpired and lists `udid` among its provisioned devices.
fn profile_covers_device(profile_data: &[u8], udid: &str) -> bool {
    let Ok(plist) = decode_mobileprovision_plist(profile_data) else {
        return false;
    };
    let Some(dict) = plist.as_dictionary() else {
        return false;
    };
    let covers = dict
        .get("ProvisionedDevices")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| arr.iter().any(|d| d.as_string() == Some(udid)));
    if !covers {
        return false;
    }
    if let Some(exp) = dict.get("ExpirationDate").and_then(|v| v.as_date()) {
        let exp_time: std::time::SystemTime = exp.into();
        if exp_time <= std::time::SystemTime::now() {
            return false;
        }
    }
    true
}

/// High-level function to sign an app with automatic provisioning
pub fn sign_app(
    app_path: &Path,
    device_udid: Option<&str>,
    hosts: AssociatedHosts,
) -> Result<ProvisioningResult> {
    // Get device
    let device = if let Some(udid) = device_udid {
        DeviceCtl::get_device(udid)?
    } else {
        DeviceCtl::wait_for_device(30)?
    };

    println!("Using device: {}", device.description().cyan());

    // Read bundle ID from app
    let info_plist = app_path.join("Info.plist");
    let bundle_id = read_bundle_id(&info_plist)?;
    super::capabilities::validate_built_app_info_plist(app_path)?;

    // Create provisioning context
    let ctx = ProvisioningContext::new(&device)?;

    // Run provisioning. If Apple refuses the API, fall back to a still-valid
    // profile already on disk so the build still installs.
    let result = match ctx.provision(&bundle_id) {
        Ok(result) => {
            cache_profile_for_reuse(&result.profile_data);
            result
        }
        Err(err) if is_pla_blocked(&err) || is_api_refused(&err) => {
            match ctx.reuse_existing_profile(app_path, &bundle_id)? {
                Some(reused) => {
                    println!(
                        "  {} Apple refused provisioning — signing with a still-valid profile already on disk.",
                        "⚠".yellow()
                    );
                    println!("    {}", format!("{err:#}").dimmed());
                    reused
                }
                None if is_pla_blocked(&err) => return Err(pla_actionable_error(err)),
                None => return Err(err),
            }
        }
        Err(err) => return Err(err),
    };
    let signing_entitlements =
        apply_capability_entitlement_policy(&result.entitlements, &bundle_id, hosts)?;

    if let Some(ref material) = result.identity_material {
        // Create temporary keychain for signing (avoids password prompts)
        let temp_keychain = TempKeychain::new().context("Failed to create temporary keychain")?;

        // Import cert + key into the temp keychain
        temp_keychain.import_identity(&material.cert_data, &material.private_key)?;

        // Sign the app using temporary keychain
        Signer::sign_with_keychain(
            app_path,
            &result.signing_identity,
            &result.profile_data,
            Some(&signing_entitlements),
            Some(&result.bundle_id),
            Some(temp_keychain.path()),
        )?;
        // temp_keychain is automatically cleaned up when dropped
    } else {
        // Provisioning reused a Keychain identity; sign using the default keychain.
        Signer::sign(
            app_path,
            &result.signing_identity,
            &result.profile_data,
            Some(&signing_entitlements),
            Some(&result.bundle_id),
        )?;
    }
    Ok(result)
}

/// Sign an `.app` with an iOS App Store distribution profile. Does not
/// require a connected device.
pub fn sign_app_for_app_store(
    app_path: &Path,
    hosts: AssociatedHosts,
) -> Result<ProvisioningResult> {
    let info_plist = app_path.join("Info.plist");
    let bundle_id = read_bundle_id(&info_plist)?;
    super::capabilities::validate_built_app_info_plist(app_path)?;

    let ctx = ProvisioningContext::for_app_store()?;
    let result = ctx.provision_app_store(&bundle_id)?;
    prepare_app_store_extensions(app_path, &result.signing_identity, |extension_id| {
        ctx.provision_app_store(extension_id)
    })?;
    cache_profile_for_reuse(&result.profile_data);
    let signing_entitlements =
        apply_capability_entitlement_policy(&result.entitlements, &bundle_id, hosts)?;

    if let Some(ref material) = result.identity_material {
        let temp_keychain = TempKeychain::new().context("Failed to create temporary keychain")?;
        temp_keychain.import_identity(&material.cert_data, &material.private_key)?;
        Signer::sign_with_keychain(
            app_path,
            &result.signing_identity,
            &result.profile_data,
            Some(&signing_entitlements),
            Some(&result.bundle_id),
            Some(temp_keychain.path()),
        )?;
    } else {
        Signer::sign(
            app_path,
            &result.signing_identity,
            &result.profile_data,
            Some(&signing_entitlements),
            Some(&result.bundle_id),
        )?;
    }
    Ok(result)
}

fn prepare_app_store_extensions(
    app_path: &Path,
    signing_identity: &str,
    mut provision: impl FnMut(&str) -> Result<ProvisioningResult>,
) -> Result<()> {
    for directory in ["PlugIns", "Extensions"] {
        let directory = app_path.join(directory);
        if !directory.exists() {
            continue;
        }
        for entry in std::fs::read_dir(directory)? {
            let extension = entry?.path();
            if extension.extension().is_none_or(|ext| ext != "appex") || !extension.is_dir() {
                continue;
            }
            let bundle_id = read_bundle_id(&extension.join("Info.plist"))?;
            let result = provision(&bundle_id)
                .with_context(|| format!("Provision App Store extension {bundle_id}"))?;
            if result.bundle_id != bundle_id || result.signing_identity != signing_identity {
                bail!(
                    "App Store extension {bundle_id} must use its own bundle ID and the host signing certificate"
                );
            }
            let sources = std::fs::read_dir(&extension)?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<std::io::Result<Vec<_>>>()?
                .into_iter()
                .filter(|path| path.extension().is_some_and(|ext| ext == "entitlements"))
                .collect::<Vec<_>>();
            if sources.len() > 1 {
                bail!("Multiple entitlement files in {}", extension.display());
            }
            let source = sources.first();
            let requested = source.map(plist::Value::from_file).transpose()?;
            let entitlements =
                extension_distribution_entitlements(&result.entitlements, requested.as_ref())
                    .with_context(|| format!("Invalid App Store entitlements for {bundle_id}"))?;
            // Signer consumes this file when it signs extensions before the host.
            let output = source
                .cloned()
                .unwrap_or_else(|| extension.join("LingXia.entitlements"));
            entitlements.to_file_xml(output)?;
            std::fs::write(
                extension.join("embedded.mobileprovision"),
                &result.profile_data,
            )?;
        }
    }
    Ok(())
}

fn extension_distribution_entitlements(
    profile: &[u8],
    requested: Option<&plist::Value>,
) -> Result<plist::Value> {
    let mut grants = plist::from_bytes::<plist::Value>(profile)?
        .into_dictionary()
        .ok_or_else(|| anyhow!("Profile entitlements must be a dictionary"))?;
    if let Some(requested) = requested {
        let requested = requested
            .as_dictionary()
            .ok_or_else(|| anyhow!("Extension entitlements must be a dictionary"))?;
        for (key, value) in requested {
            // Distribution identity and debugger access come from the profile.
            if matches!(
                key.as_str(),
                "application-identifier" | "com.apple.developer.team-identifier" | "get-task-allow"
            ) {
                continue;
            }
            if !grants
                .get(key)
                .is_some_and(|grant| entitlement_is_allowed(value, grant))
            {
                bail!(
                    "Provisioning profile does not authorize extension entitlement {key}; enable it for the extension App ID and regenerate the profile"
                );
            }
            grants.insert(key.clone(), value.clone());
        }
    }
    Ok(plist::Value::Dictionary(grants))
}

fn entitlement_is_allowed(requested: &plist::Value, grant: &plist::Value) -> bool {
    match (requested, grant) {
        (plist::Value::String(value), plist::Value::String(allowed)) => allowed
            .strip_suffix('*')
            .map_or(value == allowed, |prefix| value.starts_with(prefix)),
        (plist::Value::Array(values), plist::Value::Array(allowed)) => values.iter().all(|value| {
            allowed
                .iter()
                .any(|grant| entitlement_is_allowed(value, grant))
        }),
        _ => requested == grant,
    }
}

/// Read bundle ID from Info.plist
pub fn read_bundle_id(info_plist: &Path) -> Result<String> {
    let plist: plist::Value =
        plist::from_file(info_plist).map_err(|e| anyhow!("Failed to read Info.plist: {}", e))?;

    let dict = plist
        .as_dictionary()
        .ok_or_else(|| anyhow!("Invalid Info.plist format"))?;

    dict.get("CFBundleIdentifier")
        .and_then(|v: &plist::Value| v.as_string())
        .map(|s: &str| s.to_string())
        .ok_or_else(|| anyhow!("CFBundleIdentifier not found in Info.plist"))
}

/// Decode base64 string
fn base64_decode(data: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .context("Failed to decode base64")
}

fn base64_encode(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

fn sha1_hex_upper(data: &[u8]) -> String {
    use sha1::Digest;
    let digest = sha1::Sha1::digest(data);
    digest.iter().map(|b| format!("{:02X}", b)).collect()
}

fn is_asc_existing_cert_conflict(err: &anyhow::Error) -> bool {
    let msg = err.to_string();
    msg.contains("POST /certificates")
        && (msg.contains("HTTP 409")
            || msg.contains("current iOS Development certificate")
            || msg.contains("pending certificate request"))
}

/// Apple's refusal to register an identifier some other team already has.
fn is_identifier_taken(err: &anyhow::Error) -> bool {
    let msg = format!("{err:#}");
    msg.contains("An App ID with Identifier") && msg.contains("is not available")
}

fn is_asc_bundle_id_create_forbidden(err: &anyhow::Error) -> bool {
    let msg = err.to_string();
    msg.contains("POST /bundleIds")
        && (msg.contains("HTTP 403")
            || msg.contains("FORBIDDEN_ERROR")
            || msg.contains("not allowed to perform this operation"))
}

fn is_profile_create_conflict(err: &anyhow::Error) -> bool {
    let msg = err.to_string();
    (msg.contains("createProvisioningProfile") || msg.contains("POST /profiles"))
        && (msg.contains("HTTP 409")
            || msg.contains("already exists")
            || msg.contains("is not unique")
            || msg.contains("ENTITY_ERROR"))
}

fn apply_capability_entitlement_policy(
    profile_entitlements: &[u8],
    bundle_id: &str,
    hosts: AssociatedHosts,
) -> Result<Vec<u8>> {
    let value = plist::from_bytes::<plist::Value>(profile_entitlements)
        .context("Failed to parse profile entitlements plist")?;
    let mut entitlements = value
        .into_dictionary()
        .ok_or_else(|| anyhow!("Invalid entitlements plist format"))?;

    apply_associated_domains_policy(&mut entitlements, hosts);

    let mut granted_controlled = Vec::new();
    let mut missing_controlled = Vec::new();

    for entitlement_key in capabilities::controlled_apple_entitlements() {
        let present = entitlements.contains_key(entitlement_key);

        if present {
            granted_controlled.push(entitlement_key.to_string());
        } else {
            missing_controlled.push(entitlement_key.to_string());
        }
    }

    update_permission_cache(PermissionPlatform::Ios, bundle_id, &granted_controlled);

    if !missing_controlled.is_empty() {
        eprintln!(
            "  {} iOS restricted permissions not granted for `{}`: {}",
            "Warning:".yellow(),
            bundle_id,
            missing_controlled.join(", ")
        );
    }

    let mut output = Vec::new();
    plist::to_writer_xml(&mut output, &entitlements)
        .context("Failed to serialize filtered entitlements plist")?;
    Ok(output)
}

fn apply_associated_domains_policy(entitlements: &mut plist::Dictionary, hosts: AssociatedHosts) {
    const ASSOCIATED_DOMAINS: &str = "com.apple.developer.associated-domains";
    let services = hosts.services();
    // Apple's profiles grant the capability as the string "*" (any domain);
    // the app's signature still has to list its actual domains.
    let Some(granted) = (match entitlements.get(ASSOCIATED_DOMAINS) {
        Some(plist::Value::String(any)) if any == "*" => Some(vec![any.clone()]),
        Some(plist::Value::Array(values)) => Some(
            values
                .iter()
                .filter_map(plist::Value::as_string)
                .map(str::to_string)
                .collect::<Vec<_>>(),
        ),
        _ => None,
    }) else {
        entitlements.remove(ASSOCIATED_DOMAINS);
        let requested = services
            .iter()
            .flat_map(|(_, entries)| entries.iter().cloned())
            .collect::<Vec<_>>();
        if !requested.is_empty() {
            eprintln!(
                "  {} Associated Domains not enabled by provisioning profile; not signed: {}",
                "!".yellow(),
                requested.join(", ")
            );
        }
        return;
    };

    let any_domain = granted.iter().any(|domain| domain == "*");
    let mut domains = granted
        .iter()
        .filter(|domain| !AssociatedHosts::owns(domain) && *domain != "*")
        .cloned()
        .collect::<Vec<_>>();
    // A service whose hosts the profile does not all grant is left out; the others still sign.
    for (service, entries) in services.iter() {
        let missing = entries
            .iter()
            .filter(|domain| !any_domain && !granted.iter().any(|entry| entry == *domain))
            .cloned()
            .collect::<Vec<_>>();
        if missing.is_empty() {
            domains.extend(entries.iter().cloned());
        } else {
            eprintln!(
                "  {} Associated Domains profile mismatch; disabling {service} for this build. Missing: {}",
                "!".yellow(),
                missing.join(", ")
            );
        }
    }
    write_associated_domains(entitlements, ASSOCIATED_DOMAINS, domains);
}

fn write_associated_domains(entitlements: &mut plist::Dictionary, key: &str, domains: Vec<String>) {
    if domains.is_empty() {
        entitlements.remove(key);
    } else {
        entitlements.insert(
            key.to_string(),
            plist::Value::Array(domains.into_iter().map(plist::Value::String).collect()),
        );
    }
}

fn is_distribution_profile_type(profile_type: Option<&str>) -> bool {
    let Some(kind) = profile_type else {
        return false;
    };
    let kind = kind.to_ascii_lowercase();
    if kind.contains("development")
        || kind == "limited"
        || kind.contains("adhoc")
        || kind.contains("ad hoc")
        || kind.contains("inhouse")
        || kind.contains("in-house")
    {
        return false;
    }
    kind == "store"
        || kind.contains("app store")
        || kind.contains("distribution")
        || kind.contains("ios_app_store")
}

fn is_app_store_mobileprovision(profile: &plist::Value) -> bool {
    let Some(dict) = profile.as_dictionary() else {
        return false;
    };
    if dict.get("ProvisionedDevices").is_some() || dict.get("ProvisionsAllDevices").is_some() {
        return false;
    }
    let get_task_allow = dict
        .get("Entitlements")
        .and_then(|value| value.as_dictionary())
        .and_then(|entitlements| entitlements.get("get-task-allow"))
        .and_then(|value| value.as_boolean());
    get_task_allow != Some(true)
}

fn store_profile_matches(
    profile_data: &[u8],
    signing_identity: &str,
    bundle_identifier: &str,
) -> Result<bool> {
    Ok(
        profile_includes_signing_identity(profile_data, signing_identity)?
            && profile_matches_bundle_id(profile_data, bundle_identifier)?
            && decode_mobileprovision_plist(profile_data)
                .map(|profile| is_app_store_mobileprovision(&profile))
                .unwrap_or(false),
    )
}

fn cached_distribution_matches(
    certs: &[developer_services::DeveloperCertificate],
    cache: &CachedSigningIdentity,
) -> bool {
    let Some(cert) = certs.iter().find(|c| c.id == cache.cert_id) else {
        return false;
    };
    let Some(content) = cert.certificate_content.as_deref() else {
        return true;
    };
    match base64_decode(content) {
        Ok(der) => sha1_hex_upper(&der) == cache.signing_identity,
        Err(_) => false,
    }
}

fn match_ios_distribution_identity(
    team_id: &str,
    certs: &[developer_services::DeveloperCertificate],
    identities: &[super::keychain::SigningIdentity],
) -> Option<(String, String)> {
    let mut cert_id_by_sha1: HashMap<String, String> = HashMap::new();
    for cert in certs {
        let Some(content) = cert.certificate_content.as_deref() else {
            continue;
        };
        let Ok(der) = base64_decode(content) else {
            continue;
        };
        cert_id_by_sha1.insert(sha1_hex_upper(&der), cert.id.clone());
    }

    let mut matched: Option<(String, String)> = None;
    for identity in identities.iter().filter(|id| id.is_distribution()) {
        let sha1 = identity.sha1.to_ascii_uppercase();
        if let Some(cert_id) = cert_id_by_sha1.get(&sha1) {
            let prefer = identity.team_id() == Some(team_id);
            if matched.is_none() || prefer {
                matched = Some((cert_id.clone(), sha1));
                if prefer {
                    break;
                }
            }
        }
    }
    if matched.is_some() {
        return matched;
    }

    // The portal sometimes omits certificate bytes. One distribution cert plus
    // one keychain identity for this team is the same assumption Xcode makes.
    if cert_id_by_sha1.is_empty() && certs.len() == 1 {
        let mut team_identities = identities
            .iter()
            .filter(|id| id.is_distribution())
            .filter(|id| id.team_id() == Some(team_id));
        if let (Some(identity), None) = (team_identities.next(), team_identities.next()) {
            return Some((certs[0].id.clone(), identity.sha1.to_ascii_uppercase()));
        }
    }
    None
}

fn update_permission_cache(platform: PermissionPlatform, app_id: &str, permissions: &[String]) {
    let Ok(mut cache) = PermissionCache::load() else {
        return;
    };
    cache.set(platform, app_id, permissions);
    let _ = cache.save();
}

#[cfg(test)]
mod tests {
    use super::super::keychain::SigningIdentity;
    use super::*;

    #[test]
    fn an_identifier_of_another_team_is_told_from_other_refusals() {
        let taken = anyhow!(
            "An App ID with Identifier 'app.example.dev' is not available. Please enter a different string."
        )
        .context("addAppId");
        assert!(is_identifier_taken(&taken));
        assert!(!is_identifier_taken(&anyhow!(
            "Your maximum App ID limit has been reached"
        )));
    }

    #[test]
    fn an_apple_refusal_falls_back_to_a_cached_profile_but_a_network_failure_does_not() {
        let refused = anyhow!(
            "API request failed: GET /profiles (HTTP 401) [status=401, code=NOT_AUTHORIZED]"
        );
        assert!(is_api_refused(&refused));
        assert!(is_api_refused(&anyhow!(
            "API request failed: POST /devices (HTTP 403)"
        )));
        assert!(!is_api_refused(&anyhow!(
            "API request failed: GET /profiles (HTTP 500)"
        )));
        assert!(!is_api_refused(&anyhow!(
            "error sending request: connection reset"
        )));
    }

    fn portal_cert(id: &str, content: Option<&str>) -> developer_services::DeveloperCertificate {
        developer_services::DeveloperCertificate {
            id: id.to_string(),
            name: None,
            display_name: None,
            status: None,
            type_string: Some("Apple Distribution".to_string()),
            serial_number: None,
            expiration_date: None,
            certificate_content: content.map(str::to_string),
        }
    }

    fn identity(sha1: &str, common_name: &str) -> SigningIdentity {
        SigningIdentity {
            sha1: sha1.to_string(),
            common_name: common_name.to_string(),
        }
    }

    #[test]
    fn cached_distribution_cert_must_still_be_on_the_team() {
        let der = [1_u8, 2, 3, 4];
        let cache = CachedSigningIdentity {
            cert_id: "CERT".to_string(),
            signing_identity: sha1_hex_upper(&der),
            cert_data_b64: base64_encode(&der),
            private_key: "key".to_string(),
        };
        assert!(cached_distribution_matches(
            &[portal_cert("CERT", Some(&base64_encode(&der)))],
            &cache
        ));
        assert!(!cached_distribution_matches(
            &[portal_cert("OTHER", Some(&base64_encode(&der)))],
            &cache
        ));
        assert!(cached_distribution_matches(
            &[portal_cert("CERT", None)],
            &cache
        ));
    }

    #[test]
    fn keychain_distribution_identity_matches_the_portal_cert() {
        let der = b"distribution-cert";
        let sha1 = sha1_hex_upper(der);
        let certs = [portal_cert("CERT", Some(&base64_encode(der)))];
        let identities = [
            identity(&sha1, "Apple Development: Jane (TEAM1)"),
            identity("OTHER", "Apple Distribution: Jane (TEAM1)"),
            identity(&sha1, "Apple Distribution: Jane (TEAM1)"),
        ];
        assert_eq!(
            match_ios_distribution_identity("TEAM1", &certs, &identities),
            Some(("CERT".to_string(), sha1))
        );
    }

    #[test]
    fn one_distribution_cert_without_bytes_matches_the_team_keychain_identity() {
        let certs = [portal_cert("CERT", None)];
        let identities = [
            identity("AAA", "Apple Distribution: Other (TEAM2)"),
            identity("BBB", "Apple Distribution: Jane (TEAM1)"),
        ];
        assert_eq!(
            match_ios_distribution_identity("TEAM1", &certs, &identities),
            Some(("CERT".to_string(), "BBB".to_string()))
        );
        let two = [
            identity("BBB", "Apple Distribution: Jane (TEAM1)"),
            identity("CCC", "iPhone Distribution: Jane (TEAM1)"),
        ];
        assert_eq!(match_ios_distribution_identity("TEAM1", &certs, &two), None);
    }

    #[test]
    fn app_store_profile_has_no_devices_and_no_debug_entitlement() {
        assert!(is_distribution_profile_type(Some("store")));
        assert!(is_distribution_profile_type(Some("iOS Distribution")));
        assert!(!is_distribution_profile_type(Some("iOS Development")));
        assert!(!is_distribution_profile_type(Some("adhoc")));

        let mut store = plist::Dictionary::new();
        let mut entitlements = plist::Dictionary::new();
        entitlements.insert("get-task-allow".into(), plist::Value::Boolean(false));
        store.insert(
            "Entitlements".into(),
            plist::Value::Dictionary(entitlements),
        );
        assert!(is_app_store_mobileprovision(&plist::Value::Dictionary(
            store
        )));

        let mut ad_hoc = plist::Dictionary::new();
        ad_hoc.insert(
            "ProvisionedDevices".into(),
            plist::Value::Array(vec!["UDID".into()]),
        );
        assert!(!is_app_store_mobileprovision(&plist::Value::Dictionary(
            ad_hoc
        )));
    }

    #[test]
    fn app_store_extensions_get_their_own_profile_and_entitlements() {
        let temp = tempfile::tempdir().unwrap();
        let app = temp.path().join("Host.app");
        let extension = app.join("PlugIns/PacketTunnel.appex");
        std::fs::create_dir_all(&extension).unwrap();
        let id = "com.example.host.PacketTunnel";
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleIdentifier".into(), id.into());
        plist::Value::Dictionary(info)
            .to_file_xml(extension.join("Info.plist"))
            .unwrap();
        let entitlement = "com.apple.developer.networking.networkextension";
        let mut requested = plist::Dictionary::new();
        requested.insert(
            entitlement.into(),
            plist::Value::Array(vec!["packet-tunnel-provider".into()]),
        );
        requested.insert("get-task-allow".into(), true.into());
        plist::Value::Dictionary(requested.clone())
            .to_file_xml(extension.join("PacketTunnel.entitlements"))
            .unwrap();
        let mut grants = requested;
        grants.insert("application-identifier".into(), format!("TEAM.{id}").into());
        grants.insert("get-task-allow".into(), false.into());
        let mut bytes = Vec::new();
        plist::Value::Dictionary(grants)
            .to_writer_xml(&mut bytes)
            .unwrap();
        let mut calls = Vec::new();
        prepare_app_store_extensions(&app, "certificate", |bundle_id| {
            calls.push(bundle_id.to_string());
            Ok(ProvisioningResult {
                signing_identity: "certificate".into(),
                profile_data: b"extension-profile".to_vec(),
                bundle_id: bundle_id.into(),
                entitlements: bytes.clone(),
                identity_material: None,
            })
        })
        .unwrap();
        assert_eq!(calls, vec![id]);
        assert_eq!(
            std::fs::read(extension.join("embedded.mobileprovision")).unwrap(),
            b"extension-profile"
        );
        let signed = plist::Value::from_file(extension.join("PacketTunnel.entitlements")).unwrap();
        let signed = signed.as_dictionary().unwrap();
        assert_eq!(
            signed["application-identifier"].as_string(),
            Some(format!("TEAM.{id}").as_str())
        );
        assert_eq!(signed["get-task-allow"].as_boolean(), Some(false));
        assert_eq!(
            signed[entitlement].as_array().unwrap()[0].as_string(),
            Some("packet-tunnel-provider")
        );
    }

    #[test]
    fn app_store_extension_rejects_ungranted_entitlements() {
        let mut profile = Vec::new();
        plist::Value::Dictionary(plist::Dictionary::new())
            .to_writer_xml(&mut profile)
            .unwrap();
        let mut requested = plist::Dictionary::new();
        requested.insert(
            "com.apple.developer.networking.networkextension".into(),
            plist::Value::Array(vec!["packet-tunnel-provider".into()]),
        );
        let error = extension_distribution_entitlements(
            &profile,
            Some(&plist::Value::Dictionary(requested)),
        )
        .unwrap_err();
        assert!(error.to_string().contains("does not authorize"));
    }

    #[test]
    fn test_base64_decode() {
        let encoded = "SGVsbG8gV29ybGQ=";
        let decoded = base64_decode(encoded).unwrap();
        assert_eq!(decoded, b"Hello World");
    }

    #[test]
    fn provisioning_profile_requires_the_exact_app_identifier() {
        let profile = |application_id: &str| {
            let mut entitlements = plist::Dictionary::new();
            entitlements.insert(
                "application-identifier".to_string(),
                plist::Value::String(application_id.to_string()),
            );
            let mut root = plist::Dictionary::new();
            root.insert(
                "Entitlements".to_string(),
                plist::Value::Dictionary(entitlements),
            );
            plist::Value::Dictionary(root)
        };

        assert!(profile_plist_matches_bundle_id(
            &profile("TEAM123.app.lingxia.example.lxapp"),
            "app.lingxia.example.lxapp"
        ));
        assert!(!profile_plist_matches_bundle_id(
            &profile("TEAM123.app.lingxia.example.lxapp.boot2linux"),
            "app.lingxia.example.lxapp"
        ));
        assert!(profile_plist_matches_bundle_id(
            &profile("TEAM123.app.lingxia.*"),
            "app.lingxia.example.lxapp"
        ));
        assert!(profile_plist_matches_bundle_id(
            &profile("TEAM123.*"),
            "app.lingxia.example.lxapp"
        ));
    }

    #[test]
    fn test_capability_policy_keeps_granted_hotspot_entitlement() {
        let mut entitlements = plist::Dictionary::new();
        entitlements.insert(
            "com.apple.developer.networking.HotspotConfiguration".to_string(),
            plist::Value::Boolean(true),
        );
        entitlements.insert("get-task-allow".to_string(), plist::Value::Boolean(true));
        let mut source = Vec::new();
        plist::to_writer_xml(&mut source, &entitlements).unwrap();

        let filtered = apply_capability_entitlement_policy(
            &source,
            "app.lingxia.test",
            AssociatedHosts::default(),
        )
        .unwrap();
        let parsed = plist::from_bytes::<plist::Value>(&filtered).unwrap();
        let dict = parsed.as_dictionary().unwrap();
        assert!(dict.contains_key("com.apple.developer.networking.HotspotConfiguration"));
        assert!(dict.contains_key("get-task-allow"));
    }

    #[test]
    fn test_capability_policy_keeps_profile_when_entitlement_missing() {
        let mut source = Vec::new();
        plist::to_writer_xml(&mut source, &plist::Dictionary::new()).unwrap();

        let filtered = apply_capability_entitlement_policy(
            &source,
            "app.lingxia.test",
            AssociatedHosts::default(),
        )
        .unwrap();
        let parsed = plist::from_bytes::<plist::Value>(&filtered).unwrap();
        let dict = parsed.as_dictionary().unwrap();
        assert!(!dict.contains_key("com.apple.developer.networking.HotspotConfiguration"));
    }

    fn associated_domains_after(
        granted: plist::Value,
        app_links: &[&str],
        web_credentials: &[&str],
    ) -> Option<Vec<String>> {
        let mut entitlements = plist::Dictionary::new();
        entitlements.insert(
            "com.apple.developer.associated-domains".to_string(),
            granted,
        );
        entitlements.insert("get-task-allow".to_string(), plist::Value::Boolean(true));
        let mut source = Vec::new();
        plist::to_writer_xml(&mut source, &entitlements).unwrap();
        let owned = |hosts: &[&str]| {
            hosts
                .iter()
                .map(|host| host.to_string())
                .collect::<Vec<_>>()
        };
        let (app_links, web_credentials) = (owned(app_links), owned(web_credentials));
        let hosts = AssociatedHosts {
            app_links: &app_links,
            web_credentials: &web_credentials,
        };
        let filtered =
            apply_capability_entitlement_policy(&source, "app.lingxia.test", hosts).unwrap();
        let parsed = plist::from_bytes::<plist::Value>(&filtered).unwrap();
        let dict = parsed.as_dictionary().unwrap();
        assert!(dict.contains_key("get-task-allow"));
        dict.get("com.apple.developer.associated-domains")
            .map(|value| {
                value
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_string().unwrap().to_string())
                    .collect()
            })
    }

    fn granted_list(domains: &[&str]) -> plist::Value {
        plist::Value::Array(
            domains
                .iter()
                .map(|domain| plist::Value::String(domain.to_string()))
                .collect(),
        )
    }

    #[test]
    fn test_capability_policy_signs_requested_domains_under_a_wildcard_grant() {
        // How Apple's profiles grant the capability.
        let any = plist::Value::String("*".to_string());
        assert_eq!(
            associated_domains_after(any.clone(), &["applink.example.com"], &["id.example.com"]),
            Some(vec![
                "applinks:applink.example.com".to_string(),
                "webcredentials:id.example.com".to_string()
            ])
        );
        assert_eq!(associated_domains_after(any, &[], &[]), None);

        assert_eq!(
            associated_domains_after(
                granted_list(&["*", "webcredentials:example.com"]),
                &["applink.example.com"],
                &[]
            ),
            Some(vec!["applinks:applink.example.com".to_string()])
        );
        assert_eq!(
            associated_domains_after(plist::Value::Boolean(true), &["applink.example.com"], &[]),
            None
        );
    }

    #[test]
    fn test_capability_policy_keeps_only_requested_associated_domains() {
        let granted = granted_list(&[
            "activitycontinuation:example.com",
            "webcredentials:example.com",
            "webcredentials:other.example.com",
            "applinks:www.example.com",
            "applinks:other.example.com",
        ]);
        assert_eq!(
            associated_domains_after(granted, &["www.example.com"], &["example.com"]),
            Some(vec![
                "activitycontinuation:example.com".to_string(),
                "applinks:www.example.com".to_string(),
                "webcredentials:example.com".to_string()
            ])
        );
    }

    #[test]
    fn test_capability_policy_removes_owned_services_without_hosts() {
        let granted = granted_list(&[
            "activitycontinuation:example.com",
            "webcredentials:example.com",
            "applinks:www.example.com",
        ]);
        assert_eq!(
            associated_domains_after(granted, &[], &[]),
            Some(vec!["activitycontinuation:example.com".to_string()])
        );
    }

    #[test]
    fn test_capability_policy_disables_only_the_mismatched_service() {
        let granted = granted_list(&["webcredentials:example.com", "applinks:old.example.com"]);
        assert_eq!(
            associated_domains_after(granted.clone(), &["new.example.com"], &["example.com"]),
            Some(vec!["webcredentials:example.com".to_string()])
        );
        assert_eq!(
            associated_domains_after(granted, &["old.example.com"], &["id.example.com"]),
            Some(vec!["applinks:old.example.com".to_string()])
        );
    }
}
