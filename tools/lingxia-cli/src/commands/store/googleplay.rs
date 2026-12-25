//! Google Play submission via the Google Play Developer API v3.
//!
//! Flow: service-account OAuth2 (RS256 JWT assertion → access token) →
//! `edits.insert` → upload the `.aab` (`edits.bundles.upload`) or `.apk`
//! (`edits.apks.upload`) → `edits.tracks.update` (assign the new version code to
//! a track) → `edits.commit`.
//!
//! NOT E2E-verified — needs a real Google Play Console service account. Built to
//! the documented Developer API
//! (https://developers.google.com/android-publisher/api-ref/rest).

use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use colored::Colorize;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

use super::backend::{SubmitOptions, http};
use super::creds::GooglePlayCreds;
use super::processing::check_http_status;
use crate::http_client::{ReadJson, SendJson};

const OAUTH_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/androidpublisher";
const API: &str = "https://androidpublisher.googleapis.com/androidpublisher/v3";
const UPLOAD_API: &str = "https://androidpublisher.googleapis.com/upload/androidpublisher/v3";
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// The JSON of a 2xx answer; any other fails with the reason Google gives.
fn answer(mut resp: ureq::http::Response<ureq::Body>, what: &str) -> Result<Value> {
    if let Err(status) = check_http_status(resp.status().as_u16()) {
        let body: Value = resp.body_mut().read_json().unwrap_or_default();
        let reason = body
            .pointer("/error/message")
            .or_else(|| body.get("error_description"))
            .and_then(Value::as_str)
            .unwrap_or("no reason given");
        return Err(status.context(format!("{what} failed: {reason}")));
    }
    resp.body_mut()
        .read_json()
        .with_context(|| format!("parse the answer to {what}"))
}

struct Session {
    token: String,
}

impl Session {
    fn login(creds: &GooglePlayCreds) -> Result<Self> {
        let (client_email, private_key) = service_account(creds)?;
        let assertion = sign_assertion(&client_email, &private_key)?;
        let form = format!(
            "grant_type={}&assertion={}",
            urlencode("urn:ietf:params:oauth:grant-type:jwt-bearer"),
            urlencode(&assertion)
        );
        let resp = http()
            .post(OAUTH_TOKEN_URL)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(form.as_bytes())
            .map_err(|e| anyhow::anyhow!("Google OAuth token request failed: {e}"))?;
        let v = answer(resp, "Google sign-in")?;
        let token = v
            .get("access_token")
            .and_then(Value::as_str)
            .context("Google token response missing access_token")?
            .to_string();
        Ok(Self { token })
    }

    fn post(&self, url: &str, body: &Value) -> Result<Value> {
        let resp = http()
            .post(url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(body)
            .map_err(|e| anyhow::anyhow!("POST {url} failed: {e}"))?;
        answer(resp, &format!("POST {url}"))
    }

    fn put(&self, url: &str, body: &Value) -> Result<Value> {
        let resp = http()
            .put(url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(body)
            .map_err(|e| anyhow::anyhow!("PUT {url} failed: {e}"))?;
        answer(resp, &format!("PUT {url}"))
    }

    fn get(&self, url: &str) -> Result<Value> {
        let resp = http()
            .get(url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| anyhow::anyhow!("GET {url} failed: {e}"))?;
        answer(resp, &format!("GET {url}"))
    }

    /// Upload the artifact bytes to an `edits.*.upload` media endpoint.
    fn upload(&self, url: &str, artifact: &Path) -> Result<Value> {
        let bytes =
            std::fs::read(artifact).with_context(|| format!("read {}", artifact.display()))?;
        let resp = http()
            .post(url)
            .config()
            .timeout_global(Some(UPLOAD_TIMEOUT))
            .build()
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Content-Type", "application/octet-stream")
            .send(bytes.as_slice())
            .map_err(|e| anyhow::anyhow!("Google Play upload failed: {e}"))?;
        answer(resp, "Google Play upload")
    }
}

pub fn submit(
    creds: &GooglePlayCreds,
    pkg: &str,
    default_track: Option<&str>,
    artifact: &Path,
    opts: &SubmitOptions,
) -> Result<()> {
    let track = opts
        .track
        .clone()
        .or_else(|| default_track.map(str::to_string))
        .unwrap_or_else(|| "internal".to_string());

    let session = Session::login(creds)?;
    println!("  {} authenticated with Google Play", "✓".green());

    // 1. Open an edit transaction.
    let edit = session.post(&format!("{API}/applications/{pkg}/edits"), &json!({}))?;
    let edit_id = edit
        .get("id")
        .and_then(Value::as_str)
        .context("edits.insert response missing id")?
        .to_string();

    // 2. Upload the bundle (.aab) or apk (.apk) as upload media.
    let ext = artifact
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = if ext == "apk" { "apks" } else { "bundles" };
    let uploaded = session.upload(
        &format!("{UPLOAD_API}/applications/{pkg}/edits/{edit_id}/{kind}?uploadType=media"),
        artifact,
    )?;
    let version_code = uploaded
        .get("versionCode")
        .and_then(Value::as_i64)
        .context("upload response missing versionCode")?;
    println!(
        "  {} uploaded version code {version_code} ({kind})",
        "✓".green()
    );

    // Persist the upload as an unpublished track release.
    let mut release = json!({
        "versionCodes": [version_code.to_string()],
        "status": "draft",
    });
    if let Some(notes) = &opts.release_notes {
        release["releaseNotes"] = json!([{ "language": "en-US", "text": notes }]);
    }
    session.put(
        &format!("{API}/applications/{pkg}/edits/{edit_id}/tracks/{track}"),
        &json!({ "track": track, "releases": [release] }),
    )?;
    println!("  {} assigned to track '{track}' (draft)", "✓".green());

    // 4. Commit the edit. Without a commit the edit is discarded.
    session.post(
        &format!("{API}/applications/{pkg}/edits/{edit_id}:commit"),
        &json!({}),
    )?;
    println!("  {} committed edit {edit_id}", "✓".green());
    Ok(())
}

pub fn status(creds: &GooglePlayCreds, pkg: &str) -> Result<()> {
    let session = Session::login(creds)?;
    // Open a throwaway edit to read current track releases.
    let edit = session.post(&format!("{API}/applications/{pkg}/edits"), &json!({}))?;
    let edit_id = edit
        .get("id")
        .and_then(Value::as_str)
        .context("edits.insert response missing id")?;
    let tracks = session.get(&format!("{API}/applications/{pkg}/edits/{edit_id}/tracks"))?;
    match tracks.get("tracks").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => {
            println!("Google Play tracks for {pkg}:");
            for t in list {
                let name = t.get("track").and_then(Value::as_str).unwrap_or("?");
                let codes: Vec<String> = t
                    .get("releases")
                    .and_then(Value::as_array)
                    .map(|rs| {
                        rs.iter()
                            .filter_map(|r| r.get("status").and_then(Value::as_str))
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                println!("  track {name}: {}", codes.join(", "));
            }
        }
        _ => println!("No Google Play track releases found for {pkg} yet."),
    }
    Ok(())
}

/// Resolve `(client_email, private_key)` from the JSON key file or inline fields.
fn service_account(creds: &GooglePlayCreds) -> Result<(String, String)> {
    if let Some(path) = &creds.service_account_json {
        let path = expand(path);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("read service-account JSON {}", path.display()))?;
        let v: Value = serde_json::from_str(&text).context("parse service-account JSON")?;
        let email = v
            .get("client_email")
            .and_then(Value::as_str)
            .context("service-account JSON missing client_email")?
            .to_string();
        let key = v
            .get("private_key")
            .and_then(Value::as_str)
            .context("service-account JSON missing private_key")?
            .to_string();
        return Ok((email, key));
    }
    let email = creds
        .client_email
        .clone()
        .context("Google Play creds missing client_email")?;
    let key = creds
        .private_key
        .clone()
        .context("Google Play creds missing private_key")?;
    Ok((email, key))
}

/// Mint a short-lived RS256 JWT assertion for the OAuth2 token exchange.
fn sign_assertion(client_email: &str, private_key_pem: &str) -> Result<String> {
    let now = chrono::Utc::now().timestamp();
    let header = json!({ "alg": "RS256", "typ": "JWT" });
    let claims = json!({
        "iss": client_email,
        "scope": SCOPE,
        "aud": OAUTH_TOKEN_URL,
        "iat": now,
        "exp": now + 3600,
    });
    let signing_input = format!(
        "{}.{}",
        B64URL.encode(serde_json::to_vec(&header)?),
        B64URL.encode(serde_json::to_vec(&claims)?)
    );
    let sig = rs256_sign(private_key_pem, &signing_input)?;
    Ok(format!("{signing_input}.{}", B64URL.encode(sig)))
}

/// RS256 = RSASSA-PKCS1-v1.5 over SHA-256.
fn rs256_sign(private_key_pem: &str, signing_input: &str) -> Result<Vec<u8>> {
    use rsa::PrivateKey;
    use rsa::pkcs1v15::SigningKey;
    use rsa::pkcs8::DecodePrivateKey;
    use rsa::signature::{SignatureEncoding, Signer};

    let key = PrivateKey::from_pkcs8_pem(private_key_pem)
        .context("parse Google service-account private_key (expected PKCS#8 RSA PEM)")?;
    let signature = SigningKey::<sha2::Sha256>::new(key)
        .try_sign(signing_input.as_bytes())
        .context("RS256-sign Google service-account JWT")?;
    Ok(signature.to_vec())
}

fn expand(path: &str) -> std::path::PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    std::path::PathBuf::from(path)
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Session, rs256_sign};
    use openssl::{hash::MessageDigest, pkey::PKey, rsa::Rsa, sign::Verifier};

    #[test]
    fn a_refused_request_fails_with_googles_reason() {
        let session = Session {
            token: "token".into(),
        };
        let test_server = super::super::processing::test_server;

        let (url, server) = test_server(
            403,
            r#"{"error":{"code":403,"message":"The caller does not have permission"}}"#,
        );
        let error = format!("{:#}", session.get(&url).unwrap_err());
        server.join().unwrap();
        assert!(
            error.contains("The caller does not have permission"),
            "{error}"
        );
        assert!(error.contains("HTTP 403"), "{error}");

        let (url, server) = test_server(200, r#"{"id":"edit"}"#);
        assert_eq!(session.get(&url).unwrap()["id"], "edit");
        server.join().unwrap();
    }

    #[test]
    fn a_service_account_signature_verifies() {
        let key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
        let pem = String::from_utf8(key.private_key_to_pem_pkcs8().unwrap()).unwrap();

        let signature = rs256_sign(&pem, "header.claims").unwrap();

        let mut verifier = Verifier::new(MessageDigest::sha256(), &key).unwrap();
        assert!(
            verifier
                .verify_oneshot(&signature, b"header.claims")
                .unwrap()
        );
    }
}
