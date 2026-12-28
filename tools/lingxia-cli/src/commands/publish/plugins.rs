use anyhow::{Context, Result, bail};
use lingxia_update::{PluginVersionReq, Version};
use serde_json::Value;

pub(super) fn query(
    server: &str,
    id: &str,
    channel: &str,
    requirement: &str,
    runtime: Option<&str>,
) -> Result<Option<Value>> {
    let mut url = url::Url::parse(&format!(
        "{}/api/v2/lxapp/{}/update",
        server.trim_end_matches('/'),
        urlencoding::encode(id)
    ))?;
    url.query_pairs_mut()
        .append_pair("channel", channel)
        .append_pair("targetVersion", requirement);
    if let Some(runtime) = runtime {
        url.query_pairs_mut().append_pair("runtimeVersion", runtime);
    }
    let mut response = crate::http_client::create_agent(30)
        .get(url.as_str())
        .call()
        .with_context(|| format!("query plugin {id}@{requirement}"))?;
    parse_response(
        id,
        serde_json::from_str(&response.body_mut().read_to_string()?)?,
    )
}

fn parse_response(id: &str, mut body: Value) -> Result<Option<Value>> {
    if body.as_object().is_some_and(|obj| obj.is_empty()) {
        return Ok(None);
    }
    if !body["updateInfo"].is_object() {
        bail!("plugin {id}: expected updateInfo or an empty object");
    }
    Ok(Some(body["updateInfo"].take()))
}

pub(super) fn lock(
    manifest: &mut Value,
    mut resolve: impl FnMut(&str, &str, &str) -> Result<Option<Value>>,
) -> Result<Value> {
    let floor = crate::versions::lxapp_min_runtime(manifest)?;
    let mut locks = serde_json::Map::new();
    let Some(plugins) = manifest.get_mut("plugins") else {
        return Ok(Value::Object(locks));
    };
    for (alias, decl) in plugins
        .as_object_mut()
        .context("plugins must be an object")?
    {
        let id = super::non_empty_str(&decl["lxPluginId"], "lxPluginId")?;
        let requested = super::non_empty_str(&decl["version"], "plugin version")?;
        let req = PluginVersionReq::parse(&requested)?;
        let pkg = resolve(&id, &requested, &floor)?.with_context(|| {
            format!("plugins.{alias}: no release of {id}@{requested} for Runtime {floor}")
        })?;
        let version = super::non_empty_str(&pkg["version"], "updateInfo.version")?;
        crate::versions::check_package_version(&version)?;
        if !req.matches(&Version::parse(&version)?) {
            bail!("plugins.{alias}: server returned {id}@{version} outside {requested}");
        }
        if let Some(min) = crate::versions::lxplugin_min_runtime(&pkg)? {
            lingxia_update::ensure_runtime_satisfies(&min, &floor, &id, &version).with_context(
                || format!("plugins.{alias}: {id}@{version} requires {min}, lxapp targets {floor}"),
            )?;
        }
        let sha = super::non_empty_str(&pkg["sha256"], "updateInfo.sha256")?;
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("plugins.{alias}: invalid sha256 for {id}@{version}");
        }
        if let Some(previous) = locks.get(&id)
            && (previous["version"] != version || previous["sha256"] != sha.to_ascii_lowercase())
        {
            bail!("conflicting releases for plugin {id}");
        }
        locks.insert(id, serde_json::json!({"version":version, "requested":requested, "channel":"release", "sha256":sha.to_ascii_lowercase()}));
        decl["version"] = Value::String(version);
    }
    Ok(Value::Object(locks))
}

#[cfg(test)]
mod tests {
    use super::parse_response;
    use serde_json::json;

    #[test]
    fn only_an_empty_object_means_no_previous_release() {
        assert!(
            parse_response("pay", serde_json::json!({}))
                .unwrap()
                .is_none()
        );
        for body in [
            "null",
            "[]",
            r#"{"updateInfo":null}"#,
            r#"{"error":"unavailable"}"#,
        ] {
            assert!(parse_response("pay", serde_json::from_str(body).unwrap()).is_err());
        }
    }

    #[test]
    fn resolve_before_signing_and_refuse_incompatible_pins() {
        let mut app = json!({"minRuntime":"1.2.0","plugins":{"pay":{"lxPluginId":"shop.pay","version":"^1.0.0"}}});
        for (version, floor) in [("2.0.0", "1.0.0"), ("1.1.0", "1.3.0")] {
            assert!(
                super::lock(&mut app, |_, _, _| Ok(Some(
                    json!({"version":version,"minRuntime":floor,"sha256":"a".repeat(64)})
                )))
                .is_err()
            );
        }
        let locks = super::lock(&mut app, |id, req, target| {
            assert_eq!((id, req, target), ("shop.pay", "^1.0.0", "1.2.0"));
            Ok(Some(
                json!({"version":"1.8.1","minRuntime":"1.2.9","sha256":"a".repeat(64)}),
            ))
        })
        .unwrap();
        assert_eq!(app["plugins"]["pay"]["version"], "1.8.1");
        assert_eq!(locks["shop.pay"]["requested"], "^1.0.0");
        assert_eq!(locks["shop.pay"]["sha256"], "a".repeat(64));
    }
}
