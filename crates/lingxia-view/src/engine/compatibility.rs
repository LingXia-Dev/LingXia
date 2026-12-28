use rong::Source;
use serde::Deserialize;

const PREFIX: &str = "// LingXia View module; ";
const ABI: u32 = crate::protocol::VIEW_ABI;
const CONTRACT: &str = crate::protocol::VIEW_CONTRACT;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Manifest {
    pub(crate) view_abi: u32,
    pub(crate) contract: String,
    pub(crate) compiler: String,
    #[serde(rename = "checkpoints")]
    _checkpoints: u32,
    #[serde(default)]
    pub(crate) chunk_build_id: Option<String>,
    #[serde(default)]
    pub(crate) catalogue_chunk: Option<String>,
    #[serde(default)]
    pub(crate) catalogue_source: Option<String>,
    #[serde(default)]
    pub(crate) catalogue_languages: Vec<String>,
}

fn parse_manifest(source: &str) -> Result<Manifest, String> {
    let header = source
        .lines()
        .next()
        .and_then(|line| line.strip_prefix(PREFIX))
        .filter(|header| header.starts_with('{'))
        .ok_or("VIEW_COMPAT: not a View module; rebuild the lxapp")?;
    if header.len() > 4096 {
        return Err("VIEW_COMPAT: manifest exceeds 4096 bytes".into());
    }
    serde_json::from_str(header).map_err(|error| format!("VIEW_COMPAT: invalid manifest: {error}"))
}

// The hash covers the ABI. A 0.40 reader uses the same field IDs through
// 292 and ignores the additive live/canSeek keys in video status objects.
fn reader_abi(contract: &str) -> Option<u32> {
    if contract == CONTRACT {
        return Some(ABI);
    }
    let host = format!("{ABI}/{CONTRACT}");
    include_str!("readers.txt").lines().find_map(|line| {
        let (decoder, wire) = line.split_once(' ')?;
        let (abi, hash) = wire.split_once('/')?;
        if decoder != host || hash != contract {
            return None;
        }
        abi.parse().ok()
    })
}

pub(crate) fn validate(source: &str) -> Result<Manifest, String> {
    let manifest = parse_manifest(source)?;
    if reader_abi(&manifest.contract) != Some(manifest.view_abi) {
        return Err(format!(
            "VIEW_COMPAT: this View bundle needs View contract {}/{}, but the native host has {ABI}/{CONTRACT}; build the lxapp and the app with the same LingXia version",
            manifest.view_abi, manifest.contract
        ));
    }
    if manifest.compiler.is_empty() || manifest.compiler.len() > 128 {
        return Err("VIEW_COMPAT: invalid compiler".into());
    }
    Ok(manifest)
}

/// The system the page runs on, for `navigator.userAgent`.
const PLATFORM: &str = if cfg!(target_env = "ohos") {
    "HarmonyOS"
} else if cfg!(target_os = "ios") {
    "iOS"
} else if cfg!(target_os = "macos") {
    "macOS"
} else if cfg!(target_os = "android") {
    "Android"
} else if cfg!(windows) {
    "Windows"
} else {
    std::env::consts::OS
};

/// The system as `navigator.userAgent` names it: Android reads as Linux, so engines that sniff
/// the agent for "Android" (three's texture-compare workaround) take the standard path. Pages
/// tell the platform from the View environment, which keeps "Android".
fn ua_platform(platform: &'static str) -> &'static str {
    if platform == "Android" {
        "Linux"
    } else {
        platform
    }
}

#[cfg(test)]
pub(crate) fn install(context: &super::JSContext) -> Result<(), String> {
    install_reader(context, CONTRACT)
}

pub(crate) fn install_reader(context: &super::JSContext, contract: &str) -> Result<(), String> {
    let abi = reader_abi(contract).ok_or("VIEW_COMPAT: unsupported reader")?;
    let host = serde_json::json!({
        "viewAbi": abi, "contract": contract, "version": env!("CARGO_PKG_VERSION"),
        "platform": PLATFORM, "uaPlatform": ua_platform(PLATFORM),
    });
    context
        .eval::<()>(Source::from_bytes(format!(
            "Object.defineProperty(globalThis,'__lingxiaViewHost',{{value:Object.freeze({host})}});"
        )))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_agent_never_names_android() {
        for platform in ["HarmonyOS", "iOS", "macOS", "Android", "Windows", "linux"] {
            assert!(
                !ua_platform(platform).to_lowercase().contains("android"),
                "{platform}"
            );
        }
        assert_eq!(ua_platform("Android"), "Linux");
        assert_eq!(ua_platform("iOS"), "iOS");
    }

    #[test]
    fn unknown_contracts_are_rejected_before_any_code_runs() {
        let source = |manifest: serde_json::Value| {
            format!("{PREFIX}{manifest}\nthrow new Error('must not execute');")
        };
        let manifest = || crate::session::tests::manifest();
        assert!(validate(&source(manifest())).is_ok());
        let mut refused = Vec::new();
        let mut published = manifest();
        published["contract"] = "3a5ef554981e0803".into();
        published["viewAbi"] = 7.into();
        assert!(validate(&source(published.clone())).is_ok());
        published["viewAbi"] = 8.into();
        refused.push(published);
        for abi in [ABI - 1, ABI + 1] {
            let mut other = manifest();
            other["viewAbi"] = abi.into();
            refused.push(other);
        }
        let mut other = manifest();
        other["contract"] = "0000000000000000".into();
        refused.push(other);
        let mut later = manifest();
        later["laterField"] = serde_json::json!({"any": 1});
        refused.push(later);
        for invalid in refused {
            let error = crate::ViewSession::new(&source(invalid)).err().unwrap();
            assert!(error.starts_with("VIEW_COMPAT:"), "{error}");
        }
        assert!(validate(&format!("{PREFIX}{{bad json")).is_err());
        for not_a_module in [
            "// LingXia View module; schema 0.25\n",
            "globalThis.ran = 1;",
        ] {
            let error = validate(not_a_module).err().unwrap();
            assert!(error.contains("not a View module"), "{error}");
        }
    }
}
