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
        "{}/api/v2/lxplugin/{}/update",
        server.trim_end_matches('/'),
        urlencoding::encode(id)
    ))?;
    url.query_pairs_mut()
        .append_pair("channel", channel)
        .append_pair("version", requirement);
    if let Some(runtime) = runtime {
        url.query_pairs_mut().append_pair("runtimeVersion", runtime);
    }
    let mut response = crate::http_client::create_agent(30)
        .get(url.as_str())
        .call()
        .with_context(|| format!("query plugin {id}@{requirement}"))?;
    require_ok(response.status().as_u16(), id)?;
    parse_response(
        id,
        serde_json::from_str(&response.body_mut().read_to_string()?)?,
    )
}

fn require_ok(status: u16, id: &str) -> Result<()> {
    if status != 200 {
        bail!("plugin {id}: expected HTTP 200, received {status}");
    }
    Ok(())
}

// The newest release on the publisher's Runtime may be older than the
// global head. Compare both when advancing the whole line.
pub(super) fn predecessors(
    channel: &str,
    base: &str,
    next: &Version,
    floor: &str,
    mut lookup: impl FnMut(Option<&str>) -> Result<Option<Value>>,
) -> Result<Vec<Value>> {
    let req = PluginVersionReq::parse(base)?;
    let parse = |pkg: &Value| -> Result<Version> {
        let raw = pkg["version"]
            .as_str()
            .context("missing updateInfo.version")?;
        crate::versions::check_package_version(raw)?;
        let v = Version::parse(raw)?;
        if !req.matches(&v) {
            bail!("plugin API check: {v} outside {base}");
        }
        Ok(v)
    };
    let Some(head) = lookup(None)? else {
        return Ok(Vec::new());
    };
    let latest = parse(&head)?;
    if channel != "release" {
        return Ok(if latest < *next {
            vec![head]
        } else {
            Vec::new()
        });
    }
    if latest == *next {
        bail!("plugin {next} already released");
    }
    let mut result = Vec::new();
    if let Some(pkg) = lookup(Some(floor))? {
        let prev = parse(&pkg)?;
        if prev >= *next || prev > latest {
            bail!(
                "cannot verify API for {next}: latest compatible release on Runtime {floor} is {prev}"
            );
        }
        if prev == latest {
            if pkg["sha256"] != head["sha256"] {
                bail!("plugin release identity changed during publish");
            }
            return Ok(vec![pkg]);
        }
        result.push(pkg);
    }
    if latest < *next {
        result.push(head);
    }
    if result.is_empty() {
        bail!("cannot establish predecessor of {next} on Runtime {floor}");
    }
    Ok(result)
}

pub(super) fn download(
    server: &str,
    id: &str,
    channel: &str,
    pkg: &Value,
    env: super::AppEnv,
    signing_key: Option<&str>,
) -> Result<Vec<u8>> {
    let url = super::non_empty_str(&pkg["downloadUrl"], "updateInfo.downloadUrl")?;
    let version = super::non_empty_str(&pkg["version"], "updateInfo.version")?;
    let sha = super::non_empty_str(&pkg["sha256"], "updateInfo.sha256")?;
    if matches!(env, super::AppEnv::Prod) {
        use lingxia_update as update;
        let keys = match std::env::var("LINGXIA_PLUGIN_PUBLIC_KEYS") {
            Ok(value) => value.split(',').map(|s| s.trim().to_owned()).collect(),
            Err(_) => vec![update::public_key_base64url(&update::parse_signing_seed(
                signing_key.context("prod publish requires --update-signing-key")?,
            )?)],
        };
        update::verify_trusted_keys(&keys)?;
        let target = update::UpdateVerifyTarget {
            kind: "lxplugin".into(),
            target_id: id.into(),
            channel: channel.into(),
            platform: "any".into(),
            exact_version: Some(version.clone()),
        };
        let package = update::UpdatePackageInfo {
            version: version.clone(),
            url: url.clone(),
            checksum_sha256: sha.clone(),
            size: None,
            release_notes: None,
            min_runtime: None,
            authentication: Some(
                serde_json::from_value(pkg["authentication"].clone())
                    .context("missing plugin authentication")?,
            ),
        };
        let verified = update::verify_checked_update_as_prod_build(package, &target, &keys)?;
        if !verified.checksum_sha256.eq_ignore_ascii_case(&sha) {
            bail!("plugin {id}: signed checksum mismatch");
        }
    }
    let resolved = if url.starts_with('/') {
        format!("{}{url}", server.trim_end_matches('/'))
    } else {
        url
    };
    let mut response = crate::http_client::create_agent(30).get(&resolved).call()?;
    require_ok(response.status().as_u16(), id)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut response.body_mut().as_reader(), &mut bytes)?;
    lingxia_update::verify_archive_bytes(&bytes, &sha.to_ascii_lowercase())?;
    Ok(bytes)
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
    fn release_checks_fail_closed_on_unavailable_history() {
        let check = |branch: &str| {
            super::predecessors(
                "release",
                "^1.0.0",
                &super::Version::parse("1.0.1").unwrap(),
                "0.41.0",
                |floor| {
                    Ok(Some(
                        json!({"version":if floor==Some("0.41.0"){branch}else{"1.2.0"}}),
                    ))
                },
            )
        };
        assert_eq!(check("1.0.0").unwrap(), vec![json!({"version":"1.0.0"})]);
        assert!(check("1.2.0").is_err());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut conn, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let read = conn.read(&mut request).unwrap();
            assert!(request[..read].starts_with(
                b"GET /api/v2/lxplugin/pay/update?channel=release&version=%5E1.0.0&runtimeVersion=0.41.0 "
            ));
            conn.write_all(b"HTTP/1.1 503 Unavailable\r\nContent-Length: 2\r\n\r\n{}")
                .unwrap();
        });
        assert!(
            super::query(&url, "pay", "release", "^1.0.0", Some("0.41.0"))
                .unwrap_err()
                .to_string()
                .contains("503")
        );
        server.join().unwrap();
    }

    #[test]
    fn only_an_empty_object_means_no_previous_release() {
        assert!(parse_response("pay", json!({})).unwrap().is_none());
        assert!(parse_response("pay", json!({"updateInfo":null})).is_err());
        assert!(parse_response("pay", json!({"error":"unavailable"})).is_err());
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
