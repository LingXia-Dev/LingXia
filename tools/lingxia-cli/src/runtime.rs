use sha2::Digest;

#[derive(Debug, Clone)]
pub(crate) struct ScaffoldPackageVersions {
    /// Embedded bridge version — the npm/crate compat line.
    pub bridge: String,
}

#[derive(Debug, Clone)]
pub(crate) struct EmbeddedRuntime {
    pub bytes: &'static [u8],
    pub hash: String,
    pub source: &'static str,
}

pub(crate) fn current_scaffold_versions() -> ScaffoldPackageVersions {
    ScaffoldPackageVersions {
        bridge: env!("LINGXIA_BRIDGE_VERSION").to_string(),
    }
}

/// The page bridge runtime, built as ES2020.
pub(crate) fn embedded_runtime() -> EmbeddedRuntime {
    let bytes = include_bytes!(env!("LINGXIA_BRIDGE_RUNTIME_ES2020")).as_slice();

    EmbeddedRuntime {
        bytes,
        hash: sha256_hex(bytes),
        source: "embedded @lingxia/webview bridge runtime",
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha2::Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}
