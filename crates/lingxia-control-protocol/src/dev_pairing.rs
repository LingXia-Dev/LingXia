//! Cryptographic primitives and helpers for mobile dev-bridge pairing and
//! mutual authentication.
//!
//! Only compiled when the `dev-pairing` feature is enabled (CLI, `dev-bridge`,
//! and `lingxia/devtool`). Shipped production apps never link this module.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

/// DNS-SD service type advertised by `lingxia dev` and browsed by mobile dev hosts.
pub const MDNS_SERVICE_TYPE: &str = "_lingxia-dev._tcp";
pub const MDNS_SERVICE_TYPE_LOCAL: &str = "_lingxia-dev._tcp.local.";

/// HTTP request header names for HMAC-authenticated bundle sync.
pub const HTTP_HEADER_DEVICE: &str = "X-LingXia-Device";
pub const HTTP_HEADER_TIMESTAMP: &str = "X-LingXia-Timestamp";
pub const HTTP_HEADER_NONCE: &str = "X-LingXia-Nonce";
pub const HTTP_HEADER_AUTH: &str = "X-LingXia-Auth";
/// The CLI's MAC over a signed request's response: see [`sign_http_response`].
pub const HTTP_HEADER_RESPONSE_AUTH: &str = "X-LingXia-Response-Auth";

/// Maximum clock skew accepted for HTTP bundle HMAC timestamps.
pub const HTTP_AUTH_MAX_SKEW_SECS: i64 = 300;

/// Pairing window duration (2 minutes).
pub const PAIRING_WINDOW_SECS: u64 = 120;

/// Maximum failed pairing code attempts before the window is invalidated.
pub const PAIRING_MAX_ATTEMPTS: u32 = 3;

const AUTH_CHALLENGE_DOMAIN: &[u8] = b"lingxia-dev-auth-v1\0";
const AUTH_PROOF_DOMAIN: &[u8] = b"lingxia-dev-proof-v1\0";
const BOOTSTRAP_AEAD_INFO: &[u8] = b"lingxia-dev-bootstrap-aead-v1";
const SPAKE2_ID_CLIENT: &[u8] = b"lingxia-dev-app-v1";
const SPAKE2_ID_SERVER: &[u8] = b"lingxia-dev-cli-v1";
const PAIR_SERVER_CONFIRM_DOMAIN: &[u8] = b"lingxia-dev-pair-server-v1\0";
const PAIR_CLIENT_CONFIRM_DOMAIN: &[u8] = b"lingxia-dev-pair-client-v1\0";
const PAIR_GRANT_SIGN_DOMAIN: &[u8] = b"lingxia-dev-pair-grant-v1\0";
const PAIR_AEAD_INFO: &[u8] = b"lingxia-dev-pair-aead-v1";

/// Long-term Ed25519 identity owned by a CLI user (`~/.lingxia/dev/identity`).
#[derive(Clone)]
pub struct CliIdentity {
    signing_key: SigningKey,
}

impl std::fmt::Debug for CliIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CliIdentity")
            .field("cli_id", &self.cli_id())
            .finish()
    }
}

impl CliIdentity {
    /// Generate a fresh Ed25519 identity using the OS CSPRNG.
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        Self {
            signing_key: SigningKey::from_bytes(&bytes),
        }
    }

    /// Reconstruct from 32 raw secret key bytes.
    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self {
            signing_key: SigningKey::from_bytes(&bytes),
        }
    }

    /// Reconstruct from base64url-encoded 32-byte secret key.
    pub fn from_secret_b64(encoded: &str) -> Result<Self, String> {
        let bytes = decode_exact::<32>(encoded, "CLI secret key")?;
        Ok(Self::from_secret_bytes(bytes))
    }

    pub fn secret_b64(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.signing_key.to_bytes())
    }

    pub fn verifying_key(&self) -> VerifyingKey {
        self.signing_key.verifying_key()
    }

    /// Base64url-encoded 32-byte Ed25519 public key.
    pub fn cli_key_b64(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.verifying_key().to_bytes())
    }

    /// 32-char lowercase hex fingerprint of the public key (`SHA-256[0..16]`).
    pub fn cli_id(&self) -> String {
        fingerprint_public_key(&self.verifying_key().to_bytes())
    }

    /// Sign an auth challenge proving possession of this CLI identity.
    pub fn sign_auth_challenge(
        &self,
        client_nonce: &[u8],
        server_nonce: &[u8],
        device_id: &str,
    ) -> String {
        let msg = auth_challenge_transcript(client_nonce, server_nonce, device_id);
        let sig = self.signing_key.sign(&msg);
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    }

    /// Sign a pairing grant issued after a successful SPAKE2 handshake.
    pub fn sign_pair_grant(
        &self,
        shared_key: &[u8],
        device_id: &str,
        device_token: &str,
    ) -> String {
        let msg = pair_grant_transcript(shared_key, device_id, device_token);
        let sig = self.signing_key.sign(&msg);
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    }
}

/// Compute `cliId` (32 lowercase hex chars) from a 32-byte Ed25519 public key.
pub fn fingerprint_public_key(public_key: &[u8; 32]) -> String {
    let digest = Sha256::digest(public_key);
    hex_encode(&digest[..16])
}

/// Compute `cliId` from a base64url-encoded Ed25519 public key.
pub fn cli_id_from_key_b64(cli_key_b64: &str) -> Result<String, String> {
    let bytes = decode_exact::<32>(cli_key_b64, "CLI public key")?;
    Ok(fingerprint_public_key(&bytes))
}

/// Verify an auth challenge signature against a base64url Ed25519 public key.
pub fn verify_auth_challenge(
    cli_key_b64: &str,
    client_nonce: &[u8],
    server_nonce: &[u8],
    device_id: &str,
    signature_b64: &str,
) -> Result<(), String> {
    let key_bytes = decode_exact::<32>(cli_key_b64, "CLI public key")?;
    let verifying_key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|err| format!("invalid CLI public key: {err}"))?;
    let sig_bytes = decode_exact::<64>(signature_b64, "CLI challenge signature")?;
    let sig = Signature::from_bytes(&sig_bytes);
    let msg = auth_challenge_transcript(client_nonce, server_nonce, device_id);
    verifying_key
        .verify(&msg, &sig)
        .map_err(|_| "CLI identity signature verification failed".to_string())
}

/// Verify a pairing grant signature against a base64url Ed25519 public key.
pub fn verify_pair_grant(
    cli_key_b64: &str,
    shared_key: &[u8],
    device_id: &str,
    device_token: &str,
    signature_b64: &str,
) -> Result<(), String> {
    let key_bytes = decode_exact::<32>(cli_key_b64, "CLI public key")?;
    let verifying_key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|err| format!("invalid CLI public key: {err}"))?;
    let sig_bytes = decode_exact::<64>(signature_b64, "pairing grant signature")?;
    let sig = Signature::from_bytes(&sig_bytes);
    let msg = pair_grant_transcript(shared_key, device_id, device_token);
    verifying_key
        .verify(&msg, &sig)
        .map_err(|_| "pairing grant signature verification failed".to_string())
}

fn auth_challenge_transcript(client_nonce: &[u8], server_nonce: &[u8], device_id: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        AUTH_CHALLENGE_DOMAIN.len() + client_nonce.len() + server_nonce.len() + device_id.len(),
    );
    out.extend_from_slice(AUTH_CHALLENGE_DOMAIN);
    out.extend_from_slice(client_nonce);
    out.extend_from_slice(server_nonce);
    out.extend_from_slice(device_id.as_bytes());
    out
}

fn pair_grant_transcript(shared_key: &[u8], device_id: &str, device_token: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        PAIR_GRANT_SIGN_DOMAIN.len() + shared_key.len() + device_id.len() + device_token.len(),
    );
    out.extend_from_slice(PAIR_GRANT_SIGN_DOMAIN);
    out.extend_from_slice(shared_key);
    out.extend_from_slice(device_id.as_bytes());
    out.extend_from_slice(device_token.as_bytes());
    out
}

/// Generate a random 256-bit token encoded as base64url (no pad).
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// What a USB launch hands the app (`lxDevBootstrap`, `LX_DEV_BOOTSTRAP`): the one-time
/// token and the CLI's public key, so the app trusts only that CLI with it. Neither
/// base64url half holds a `.`.
pub fn usb_bootstrap_payload(token: &str, cli_key_b64: &str) -> String {
    format!("{token}.{cli_key_b64}")
}

/// The token and CLI key of a [`usb_bootstrap_payload`]; `None` when either is missing.
pub fn parse_usb_bootstrap(payload: &str) -> Option<(&str, &str)> {
    let (token, cli_key) = payload.trim().split_once('.')?;
    (!token.is_empty() && !cli_key.is_empty()).then_some((token, cli_key))
}

/// Generate a random 256-bit nonce encoded as base64url (no pad).
pub fn random_nonce() -> String {
    random_token()
}

/// Generate a random 128-bit device id encoded as 32 lowercase hex chars.
pub fn random_device_id() -> String {
    let mut bytes = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex_encode(&bytes)
}

/// Whether `id` has the form [`random_device_id`] gives. A peer's id is checked before
/// it is logged, cut or stored.
pub fn is_device_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Generate a random 6-digit pairing code (`000000..=999999`).
pub fn random_pairing_code() -> String {
    let mut bytes = [0u8; 4];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let value = u32::from_be_bytes(bytes) % 1_000_000;
    format!("{value:06}")
}

/// Normalize user-entered pairing code (strip spaces/hyphens), requiring 6 ASCII digits.
pub fn normalize_pairing_code(raw: &str) -> Result<String, String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 6 {
        return Err("pairing code must be 6 digits".to_string());
    }
    Ok(digits)
}

/// Format a 6-digit pairing code for display as `"123 456"`.
pub fn format_pairing_code(code: &str) -> String {
    if code.len() == 6 {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code.to_string()
    }
}

/// Compute `HMAC-SHA256(token, domain || server_nonce || client_nonce || device_id)`.
pub fn compute_auth_proof(
    token_b64: &str,
    server_nonce: &[u8],
    client_nonce: &[u8],
    device_id: &str,
) -> Result<String, String> {
    let token_bytes = URL_SAFE_NO_PAD
        .decode(token_b64.trim())
        .map_err(|err| format!("invalid token encoding: {err}"))?;
    let mut mac =
        HmacSha256::new_from_slice(&token_bytes).map_err(|err| format!("HMAC key error: {err}"))?;
    mac.update(AUTH_PROOF_DOMAIN);
    mac.update(server_nonce);
    mac.update(client_nonce);
    mac.update(device_id.as_bytes());
    let tag = mac.finalize().into_bytes();
    Ok(URL_SAFE_NO_PAD.encode(tag))
}

/// Constant-time verification of an auth proof.
pub fn verify_auth_proof(
    token_b64: &str,
    server_nonce: &[u8],
    client_nonce: &[u8],
    device_id: &str,
    presented_proof_b64: &str,
) -> bool {
    let Ok(expected) = compute_auth_proof(token_b64, server_nonce, client_nonce, device_id) else {
        return false;
    };
    let Ok(expected_bytes) = URL_SAFE_NO_PAD.decode(expected) else {
        return false;
    };
    let Ok(presented_bytes) = URL_SAFE_NO_PAD.decode(presented_proof_b64.trim()) else {
        return false;
    };
    expected_bytes.len() == presented_bytes.len()
        && bool::from(expected_bytes.ct_eq(&presented_bytes))
}

/// Encrypt a newly issued `device_token` under a key derived from `bootstrap` and nonces.
/// Returns `(ciphertext_b64, nonce_b64)`.
pub fn encrypt_bootstrap_device_token(
    bootstrap_b64: &str,
    server_nonce: &[u8],
    client_nonce: &[u8],
    device_token: &str,
) -> Result<(String, String), String> {
    let bootstrap_bytes = URL_SAFE_NO_PAD
        .decode(bootstrap_b64.trim())
        .map_err(|err| format!("invalid bootstrap token: {err}"))?;
    let mut salt = Vec::with_capacity(server_nonce.len() + client_nonce.len());
    salt.extend_from_slice(server_nonce);
    salt.extend_from_slice(client_nonce);
    let key = derive_aead_key(&bootstrap_bytes, &salt, BOOTSTRAP_AEAD_INFO)?;
    aead_encrypt(&key, device_token.as_bytes())
}

/// Decrypt a rotated `device_token` received in `AuthResult`.
pub fn decrypt_bootstrap_device_token(
    bootstrap_b64: &str,
    server_nonce: &[u8],
    client_nonce: &[u8],
    ciphertext_b64: &str,
    nonce_b64: &str,
) -> Result<String, String> {
    let bootstrap_bytes = URL_SAFE_NO_PAD
        .decode(bootstrap_b64.trim())
        .map_err(|err| format!("invalid bootstrap token: {err}"))?;
    let mut salt = Vec::with_capacity(server_nonce.len() + client_nonce.len());
    salt.extend_from_slice(server_nonce);
    salt.extend_from_slice(client_nonce);
    let key = derive_aead_key(&bootstrap_bytes, &salt, BOOTSTRAP_AEAD_INFO)?;
    let plain = aead_decrypt(&key, ciphertext_b64, nonce_b64)?;
    String::from_utf8(plain).map_err(|err| format!("invalid UTF-8 in device token: {err}"))
}

// ---------------------------------------------------------------------------
// SPAKE2 Pairing (Path C)
// ---------------------------------------------------------------------------

/// Payload encrypted and delivered by the CLI upon successful SPAKE2 pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairGrant {
    pub cli_id: String,
    pub cli_key: String,
    pub device_token: String,
    pub signature: String,
}

/// Client (app) side of a SPAKE2 pairing handshake.
pub struct PairClient {
    state: Spake2<Ed25519Group>,
    outbound_msg: Vec<u8>,
}

impl PairClient {
    pub fn start(code: &str) -> Result<(Self, String), String> {
        let code = normalize_pairing_code(code)?;
        let (state, outbound_msg) = Spake2::<Ed25519Group>::start_a(
            &Password::new(code.as_bytes()),
            &Identity::new(SPAKE2_ID_CLIENT),
            &Identity::new(SPAKE2_ID_SERVER),
        );
        let msg_b64 = URL_SAFE_NO_PAD.encode(&outbound_msg);
        Ok((
            Self {
                state,
                outbound_msg,
            },
            msg_b64,
        ))
    }

    /// Finish SPAKE2 with the server's message, verify `server_confirm`, and
    /// return `(shared_key, client_confirm_b64, server_confirm_ok)`.
    /// Even when `server_confirm_ok` is false, the caller should still send
    /// `client_confirm_b64` so the server can count the failed attempt.
    pub fn finish(
        self,
        server_msg_b64: &str,
        server_confirm_b64: &str,
        device_id: &str,
    ) -> Result<(Vec<u8>, String, bool), String> {
        let server_msg = URL_SAFE_NO_PAD
            .decode(server_msg_b64.trim())
            .map_err(|err| format!("invalid server SPAKE2 message: {err}"))?;
        let shared_key = self
            .state
            .finish(&server_msg)
            .map_err(|err| format!("SPAKE2 client finish failed: {err:?}"))?;
        let expected_server = compute_pair_confirm(
            PAIR_SERVER_CONFIRM_DOMAIN,
            &shared_key,
            &self.outbound_msg,
            &server_msg,
            device_id,
        )?;
        let server_ok = ct_eq_b64(&expected_server, server_confirm_b64);
        let client_confirm = compute_pair_confirm(
            PAIR_CLIENT_CONFIRM_DOMAIN,
            &shared_key,
            &self.outbound_msg,
            &server_msg,
            device_id,
        )?;
        Ok((shared_key, client_confirm, server_ok))
    }
}

/// Server (CLI) side of a SPAKE2 pairing handshake.
pub struct PairServer {
    shared_key: Vec<u8>,
    client_msg: Vec<u8>,
    server_msg: Vec<u8>,
    device_id: String,
}

impl PairServer {
    pub fn respond(
        code: &str,
        client_msg_b64: &str,
        device_id: &str,
    ) -> Result<(Self, String, String), String> {
        let code = normalize_pairing_code(code)?;
        let client_msg = URL_SAFE_NO_PAD
            .decode(client_msg_b64.trim())
            .map_err(|err| format!("invalid client SPAKE2 message: {err}"))?;
        let (state, server_msg) = Spake2::<Ed25519Group>::start_b(
            &Password::new(code.as_bytes()),
            &Identity::new(SPAKE2_ID_CLIENT),
            &Identity::new(SPAKE2_ID_SERVER),
        );
        let shared_key = state
            .finish(&client_msg)
            .map_err(|err| format!("SPAKE2 server finish failed: {err:?}"))?;
        let server_confirm = compute_pair_confirm(
            PAIR_SERVER_CONFIRM_DOMAIN,
            &shared_key,
            &client_msg,
            &server_msg,
            device_id,
        )?;
        let server_msg_b64 = URL_SAFE_NO_PAD.encode(&server_msg);
        Ok((
            Self {
                shared_key,
                client_msg,
                server_msg,
                device_id: device_id.to_string(),
            },
            server_msg_b64,
            server_confirm,
        ))
    }

    pub fn verify_client_confirm(&self, presented_b64: &str) -> bool {
        let Ok(expected) = compute_pair_confirm(
            PAIR_CLIENT_CONFIRM_DOMAIN,
            &self.shared_key,
            &self.client_msg,
            &self.server_msg,
            &self.device_id,
        ) else {
            return false;
        };
        ct_eq_b64(&expected, presented_b64)
    }

    pub fn shared_key(&self) -> &[u8] {
        &self.shared_key
    }

    /// Sign and AEAD-encrypt a [`PairGrant`] for the newly paired device.
    /// Returns `(ciphertext_b64, nonce_b64)`.
    pub fn issue_encrypted_grant(
        &self,
        identity: &CliIdentity,
        device_token: &str,
    ) -> Result<(String, String), String> {
        let signature = identity.sign_pair_grant(&self.shared_key, &self.device_id, device_token);
        let grant = PairGrant {
            cli_id: identity.cli_id(),
            cli_key: identity.cli_key_b64(),
            device_token: device_token.to_string(),
            signature,
        };
        let payload = serde_json::to_vec(&grant)
            .map_err(|err| format!("failed to serialize PairGrant: {err}"))?;
        let key = derive_aead_key(&self.shared_key, &[], PAIR_AEAD_INFO)?;
        aead_encrypt(&key, &payload)
    }
}

/// Decrypt and verify a [`PairGrant`] received by the app in `PairResult`.
pub fn decrypt_and_verify_pair_grant(
    shared_key: &[u8],
    device_id: &str,
    ciphertext_b64: &str,
    nonce_b64: &str,
) -> Result<PairGrant, String> {
    let key = derive_aead_key(shared_key, &[], PAIR_AEAD_INFO)?;
    let plain = aead_decrypt(&key, ciphertext_b64, nonce_b64)?;
    let grant: PairGrant = serde_json::from_slice(&plain)
        .map_err(|err| format!("invalid PairGrant payload: {err}"))?;
    let derived_id = cli_id_from_key_b64(&grant.cli_key)?;
    if derived_id != grant.cli_id {
        return Err("PairGrant cliId does not match cliKey fingerprint".to_string());
    }
    verify_pair_grant(
        &grant.cli_key,
        shared_key,
        device_id,
        &grant.device_token,
        &grant.signature,
    )?;
    Ok(grant)
}

fn compute_pair_confirm(
    domain: &[u8],
    shared_key: &[u8],
    client_msg: &[u8],
    server_msg: &[u8],
    device_id: &str,
) -> Result<String, String> {
    let mut mac =
        HmacSha256::new_from_slice(shared_key).map_err(|err| format!("HMAC key error: {err}"))?;
    mac.update(domain);
    mac.update(client_msg);
    mac.update(server_msg);
    mac.update(device_id.as_bytes());
    Ok(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

// ---------------------------------------------------------------------------
// HTTP Bundle HMAC Auth
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpAuthHeaders {
    pub device_id: String,
    pub timestamp: i64,
    pub nonce: String,
    pub auth: String,
}

/// Sign an HTTP bundle request using `HMAC-SHA256(device_token, method\npath\ntimestamp\nnonce\ndevice_id)`.
pub fn sign_http_request(
    device_id: &str,
    device_token_b64: &str,
    method: &str,
    path: &str,
    timestamp: i64,
) -> Result<HttpAuthHeaders, String> {
    let nonce = random_nonce();
    let auth = compute_http_hmac(device_token_b64, method, path, timestamp, &nonce, device_id)?;
    Ok(HttpAuthHeaders {
        device_id: device_id.to_string(),
        timestamp,
        nonce,
        auth,
    })
}

/// Verify an HTTP bundle request's HMAC headers.
pub fn verify_http_request(
    device_token_b64: &str,
    method: &str,
    path: &str,
    headers: &HttpAuthHeaders,
    now_unix_secs: i64,
) -> bool {
    // `abs_diff`: the timestamp is the peer's, and `now - i64::MIN` overflows.
    if now_unix_secs.abs_diff(headers.timestamp) > HTTP_AUTH_MAX_SKEW_SECS as u64 {
        return false;
    }
    if headers.nonce.is_empty() || headers.device_id.is_empty() {
        return false;
    }
    let Ok(expected) = compute_http_hmac(
        device_token_b64,
        method,
        path,
        headers.timestamp,
        &headers.nonce,
        &headers.device_id,
    ) else {
        return false;
    };
    ct_eq_b64(&expected, &headers.auth)
}

fn compute_http_hmac(
    token_b64: &str,
    method: &str,
    path: &str,
    timestamp: i64,
    nonce: &str,
    device_id: &str,
) -> Result<String, String> {
    let token_bytes = URL_SAFE_NO_PAD
        .decode(token_b64.trim())
        .map_err(|err| format!("invalid device token: {err}"))?;
    let mut mac =
        HmacSha256::new_from_slice(&token_bytes).map_err(|err| format!("HMAC key error: {err}"))?;
    mac.update(method.as_bytes());
    mac.update(b"\n");
    mac.update(path.as_bytes());
    mac.update(b"\n");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b"\n");
    mac.update(nonce.as_bytes());
    mac.update(b"\n");
    mac.update(device_id.as_bytes());
    Ok(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

const HTTP_RESPONSE_DOMAIN: &[u8] = b"lingxia-dev-http-response-v1";

/// `HMAC-SHA256(device_token, domain ‖ request nonce ‖ status ‖ SHA-256(body))`: proves a
/// response came from the CLI the device paired with, for this request. Without it any host
/// at a remembered address, or on the path, could serve the device a bundle.
pub fn sign_http_response(
    device_token_b64: &str,
    request_nonce: &str,
    status: u16,
    body: &[u8],
) -> Result<String, String> {
    let token_bytes = URL_SAFE_NO_PAD
        .decode(device_token_b64.trim())
        .map_err(|err| format!("invalid device token: {err}"))?;
    let mut mac =
        HmacSha256::new_from_slice(&token_bytes).map_err(|err| format!("HMAC key error: {err}"))?;
    mac.update(HTTP_RESPONSE_DOMAIN);
    mac.update(&(request_nonce.len() as u64).to_be_bytes());
    mac.update(request_nonce.as_bytes());
    mac.update(&status.to_be_bytes());
    mac.update(&Sha256::digest(body));
    Ok(URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

/// Whether `auth` is [`sign_http_response`] of this response to the request sent with
/// `request_nonce`.
pub fn verify_http_response(
    device_token_b64: &str,
    request_nonce: &str,
    status: u16,
    body: &[u8],
    auth: &str,
) -> bool {
    sign_http_response(device_token_b64, request_nonce, status, body)
        .is_ok_and(|expected| ct_eq_b64(&expected, auth))
}

// ---------------------------------------------------------------------------
// Project Hash (mDNS TXT)
// ---------------------------------------------------------------------------

/// Short project hash for mDNS TXT `project=<hash>` (12 lowercase hex chars).
pub fn project_hash(project_root: &str) -> String {
    let digest = Sha256::digest(project_root.as_bytes());
    hex_encode(&digest[..6])
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn derive_aead_key(ikm: &[u8], salt: &[u8], info: &[u8]) -> Result<[u8; 32], String> {
    let hk = Hkdf::<Sha256>::new(if salt.is_empty() { None } else { Some(salt) }, ikm);
    let mut okm = [0u8; 32];
    hk.expand(info, &mut okm)
        .map_err(|_| "HKDF expansion failed".to_string())?;
    Ok(okm)
}

fn aead_encrypt(key_bytes: &[u8; 32], plaintext: &[u8]) -> Result<(String, String), String> {
    let key = Key::<Aes256Gcm>::from(*key_bytes);
    let cipher = Aes256Gcm::new(&key);
    let mut nonce_bytes = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from(nonce_bytes);
    let ciphertext = cipher
        .encrypt(&nonce, plaintext)
        .map_err(|_| "AEAD encryption failed".to_string())?;
    Ok((
        URL_SAFE_NO_PAD.encode(ciphertext),
        URL_SAFE_NO_PAD.encode(nonce_bytes),
    ))
}

fn aead_decrypt(
    key_bytes: &[u8; 32],
    ciphertext_b64: &str,
    nonce_b64: &str,
) -> Result<Vec<u8>, String> {
    let ciphertext = URL_SAFE_NO_PAD
        .decode(ciphertext_b64.trim())
        .map_err(|err| format!("invalid ciphertext encoding: {err}"))?;
    let nonce_bytes = decode_exact::<12>(nonce_b64, "AEAD nonce")?;
    let key = Key::<Aes256Gcm>::from(*key_bytes);
    let cipher = Aes256Gcm::new(&key);
    let nonce = Nonce::from(nonce_bytes);
    cipher
        .decrypt(&nonce, ciphertext.as_slice())
        .map_err(|_| "AEAD decryption failed".to_string())
}

fn decode_exact<const N: usize>(encoded: &str, label: &str) -> Result<[u8; N], String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(encoded.trim())
        .map_err(|err| format!("invalid {label} base64: {err}"))?;
    bytes
        .try_into()
        .map_err(|_| format!("invalid {label} length (expected {N} bytes)"))
}

fn ct_eq_b64(a: &str, b: &str) -> bool {
    let Ok(ab) = URL_SAFE_NO_PAD.decode(a.trim()) else {
        return false;
    };
    let Ok(bb) = URL_SAFE_NO_PAD.decode(b.trim()) else {
        return false;
    };
    ab.len() == bb.len() && bool::from(ab.ct_eq(&bb))
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_device_id_is_hex() {
        assert!(is_device_id(&random_device_id()));
        assert!(!is_device_id("abcdefg\u{e9}12"));
        assert!(!is_device_id("abc"));
        assert!(!is_device_id(&"a".repeat(65)));
    }

    #[test]
    fn an_extreme_timestamp_is_out_of_skew() {
        let token = random_token();
        for timestamp in [i64::MIN, i64::MAX] {
            let mut headers = sign_http_request("dev", &token, "GET", "/a", 0).unwrap();
            headers.timestamp = timestamp;
            assert!(!verify_http_request(
                &token,
                "GET",
                "/a",
                &headers,
                1_700_000_000
            ));
        }
    }

    #[test]
    fn a_response_mac_binds_the_request_status_and_body() {
        let token = random_token();
        let auth = sign_http_response(&token, "n1", 200, b"bundle").unwrap();
        assert!(verify_http_response(&token, "n1", 200, b"bundle", &auth));
        assert!(!verify_http_response(&token, "n2", 200, b"bundle", &auth));
        assert!(!verify_http_response(&token, "n1", 404, b"bundle", &auth));
        assert!(!verify_http_response(&token, "n1", 200, b"bundlx", &auth));
        assert!(!verify_http_response(
            &random_token(),
            "n1",
            200,
            b"bundle",
            &auth
        ));
    }

    #[test]
    fn a_usb_bootstrap_carries_its_cli_key() {
        let identity = CliIdentity::generate();
        let payload = usb_bootstrap_payload("tok", &identity.cli_key_b64());
        assert_eq!(
            parse_usb_bootstrap(&payload),
            Some(("tok", identity.cli_key_b64().as_str()))
        );
        assert_eq!(parse_usb_bootstrap("tok"), None);
        assert_eq!(parse_usb_bootstrap("tok."), None);
    }

    use super::*;

    #[test]
    fn cli_identity_sign_and_verify_challenge() {
        let id = CliIdentity::generate();
        let restored = CliIdentity::from_secret_b64(&id.secret_b64()).unwrap();
        assert_eq!(id.cli_id(), restored.cli_id());
        assert_eq!(id.cli_key_b64(), restored.cli_key_b64());
        assert_eq!(cli_id_from_key_b64(&id.cli_key_b64()).unwrap(), id.cli_id());

        let sig = id.sign_auth_challenge(b"c-nonce", b"s-nonce", "dev-1");
        verify_auth_challenge(&id.cli_key_b64(), b"c-nonce", b"s-nonce", "dev-1", &sig).unwrap();
        assert!(
            verify_auth_challenge(&id.cli_key_b64(), b"c-nonce", b"wrong", "dev-1", &sig).is_err()
        );
    }

    #[test]
    fn auth_proof_and_bootstrap_rotation() {
        let bootstrap = random_token();
        let device_token = random_token();
        let device_id = random_device_id();
        let proof = compute_auth_proof(&bootstrap, b"snonce", b"cnonce", &device_id).unwrap();
        assert!(verify_auth_proof(
            &bootstrap, b"snonce", b"cnonce", &device_id, &proof
        ));
        assert!(!verify_auth_proof(
            &device_token,
            b"snonce",
            b"cnonce",
            &device_id,
            &proof
        ));

        let (ct, nonce) =
            encrypt_bootstrap_device_token(&bootstrap, b"snonce", b"cnonce", &device_token)
                .unwrap();
        let decrypted =
            decrypt_bootstrap_device_token(&bootstrap, b"snonce", b"cnonce", &ct, &nonce).unwrap();
        assert_eq!(decrypted, device_token);
    }

    #[test]
    fn spake2_pairing_roundtrip_and_wrong_code() {
        let identity = CliIdentity::generate();
        let device_id = random_device_id();
        let device_token = random_token();
        let code = "482913";

        let (client, client_msg) = PairClient::start("482 913").unwrap();
        let (server, server_msg, server_confirm) =
            PairServer::respond(code, &client_msg, &device_id).unwrap();
        let (shared_key, client_confirm, server_ok) = client
            .finish(&server_msg, &server_confirm, &device_id)
            .unwrap();
        assert!(server_ok);
        assert!(server.verify_client_confirm(&client_confirm));

        let (ct, nonce) = server
            .issue_encrypted_grant(&identity, &device_token)
            .unwrap();
        let grant = decrypt_and_verify_pair_grant(&shared_key, &device_id, &ct, &nonce).unwrap();
        assert_eq!(grant.cli_id, identity.cli_id());
        assert_eq!(grant.cli_key, identity.cli_key_b64());
        assert_eq!(grant.device_token, device_token);

        // Wrong code must fail both server_confirm and client_confirm.
        let (bad_client, bad_msg) = PairClient::start("000000").unwrap();
        let (srv2, srv2_msg, srv2_confirm) =
            PairServer::respond(code, &bad_msg, &device_id).unwrap();
        let (_, bad_confirm, srv2_ok) = bad_client
            .finish(&srv2_msg, &srv2_confirm, &device_id)
            .unwrap();
        assert!(!srv2_ok);
        assert!(!srv2.verify_client_confirm(&bad_confirm));
    }

    #[test]
    fn http_hmac_sign_and_verify() {
        let device_id = random_device_id();
        let token = random_token();
        let headers = sign_http_request(
            &device_id,
            &token,
            "GET",
            "/__lingxia/dev/lxapp/com.demo/manifest.json",
            1_700_000_000,
        )
        .unwrap();
        assert!(verify_http_request(
            &token,
            "GET",
            "/__lingxia/dev/lxapp/com.demo/manifest.json",
            &headers,
            1_700_000_050,
        ));
        // Tampered path rejected
        assert!(!verify_http_request(
            &token,
            "GET",
            "/__lingxia/dev/lxapp/com.other/manifest.json",
            &headers,
            1_700_000_050,
        ));
        // Expired timestamp rejected
        assert!(!verify_http_request(
            &token,
            "GET",
            "/__lingxia/dev/lxapp/com.demo/manifest.json",
            &headers,
            1_700_000_400,
        ));
    }
}
