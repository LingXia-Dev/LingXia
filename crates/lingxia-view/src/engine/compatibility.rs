use rong::Source;
use serde::Deserialize;

const PREFIX: &str = "// LingXia View module; ";
const ABI: u32 = crate::protocol::VIEW_ABI;

// Unknown fields are ignored: an older host must load a newer module, and a field it has to
// understand goes into `requiredFeatures`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Manifest {
    pub(crate) view_abi: u32,
    pub(crate) min_field: usize,
    pub(crate) required_features: Vec<String>,
    pub(crate) compiler: String,
    #[serde(default)]
    pub(crate) chunk_build_id: Option<String>,
    #[serde(default)]
    pub(crate) catalogue_chunk: Option<String>,
    #[serde(default)]
    pub(crate) catalogue_source: Option<String>,
    #[serde(default)]
    pub(crate) catalogue_languages: Vec<String>,
}

pub(crate) fn parse_manifest(source: &str) -> Result<Manifest, String> {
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

/// The module's manifest, once this host can run what it requires.
pub(crate) fn validate(source: &str) -> Result<Manifest, String> {
    let manifest = parse_manifest(source)?;
    if manifest.view_abi != ABI {
        return Err(format!(
            "VIEW_COMPAT: View ABI {} required, host provides {ABI}",
            manifest.view_abi
        ));
    }
    if manifest.min_field >= crate::protocol::FIELDS.len() {
        return Err(format!(
            "VIEW_COMPAT: wire field {} is unavailable",
            manifest.min_field
        ));
    }
    if manifest.compiler.is_empty()
        || manifest.compiler.len() > 128
        || manifest.required_features.len() > 32
    {
        return Err("VIEW_COMPAT: invalid compiler or feature inventory".into());
    }
    for feature in &manifest.required_features {
        if !super::features()
            .iter()
            .any(|known| known.name() == feature)
        {
            return Err(format!("VIEW_COMPAT: host lacks {feature}"));
        }
    }
    Ok(manifest)
}

/// A page, chunk or catalogue must be a script module; an older bundle is rebuilt, never run.
pub(crate) fn script_module(manifest: &Manifest) -> Result<(), String> {
    let feature = super::Feature::ScriptModules.name();
    if manifest.required_features.iter().any(|f| f == feature) {
        Ok(())
    } else {
        Err(format!(
            "VIEW_COMPAT: this View bundle predates {feature}; rebuild the lxapp"
        ))
    }
}

pub(crate) fn install(context: &super::JSContext) -> Result<(), String> {
    let features: Vec<&str> = super::features()
        .iter()
        .map(|feature| feature.name())
        .collect();
    let host = serde_json::json!({
        "viewAbi": ABI, "maxField": crate::protocol::FIELDS.len() - 1, "features": features,
        "version": env!("CARGO_PKG_VERSION"),
    });
    context.eval::<()>(Source::from_bytes(format!(
        "Object.defineProperty(globalThis,'__lingxiaViewHost',{{value:Object.freeze({{...{host},features:Object.freeze({})}})}});",
        serde_json::to_string(&features).unwrap()
    ))).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_rejects_unknown_requirements_before_executing_code() {
        let source = |abi, field, features| {
            format!(
                "{PREFIX}{}\nthrow new Error('must not execute');",
                serde_json::json!({"viewAbi":abi,"minField":field,"requiredFeatures":features,"compiler":"0.25.1"})
            )
        };
        assert!(validate(&source(ABI, 102, vec!["candidate-transactions"])).is_ok());
        let bounded = validate(&source(ABI, 102, vec!["bounded-jobs"]));
        assert_eq!(
            bounded.is_ok(),
            super::super::supports(super::super::Feature::BoundedJobs)
        );
        for invalid in [
            // Equality both ways: a host of the previous ABI refuses this one's bundles, as this host refuses its.
            source(ABI - 1, 102, vec![]),
            source(ABI + 1, 102, vec![]),
            source(ABI, 999, vec![]),
            source(ABI, 102, vec!["unknown"]),
        ] {
            assert!(
                crate::ViewSession::new(&invalid)
                    .err()
                    .unwrap()
                    .starts_with("VIEW_COMPAT:")
            );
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

    #[test]
    fn a_manifest_field_this_host_does_not_know_still_loads() {
        let manifest = serde_json::json!({"viewAbi":ABI,"minField":0,"requiredFeatures":[],"compiler":"9.0.0","laterField":{"any":1}});
        let module = crate::session::tests::script_module(
            &format!(
                "{}\nfunction render(){{return h('text',{{}},'hi')}}\n__lingxiaPublish(render);",
                include_str!("../session/tests/runtime.js")
            ),
            manifest,
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        assert!(page.layout(200, 100, 1.0).is_ok());
    }
}
