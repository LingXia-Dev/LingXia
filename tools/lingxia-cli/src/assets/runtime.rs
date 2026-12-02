use crate::runtime;
use colored::Colorize;

pub(super) struct PreparedRuntimeAsset {
    pub(super) bytes: Vec<u8>,
    pub(super) runtime_hash: String,
}

pub(super) fn prepare_runtime_asset() -> PreparedRuntimeAsset {
    let resolved = runtime::embedded_runtime();
    println!("  {} bridge-runtime.js ← {}", "✓".green(), resolved.source);

    PreparedRuntimeAsset {
        bytes: resolved.bytes.to_vec(),
        runtime_hash: resolved.hash,
    }
}
