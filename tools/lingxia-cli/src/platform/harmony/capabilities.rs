use super::AgcConnectClient;
use super::project::MANAGED_ACL_PERMISSIONS;
use crate::permission_cache::{PermissionCache, PermissionPlatform};
use anyhow::{Context, Result};
use colored::Colorize;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct AclPermissionResolution {
    pub effective_permissions: Vec<String>,
    pub missing_permissions: Vec<String>,
    pub can_sync_managed_permissions: bool,
}

pub fn controlled_harmony_acl_permissions() -> impl Iterator<Item = &'static str> {
    MANAGED_ACL_PERMISSIONS.iter().copied()
}

pub fn resolve_effective_acl_permissions(package_name: &str) -> AclPermissionResolution {
    let required_permissions = controlled_harmony_acl_permissions()
        .map(str::to_string)
        .collect::<Vec<_>>();
    if required_permissions.is_empty() {
        return AclPermissionResolution {
            effective_permissions: Vec::new(),
            missing_permissions: Vec::new(),
            can_sync_managed_permissions: true,
        };
    }

    let mut granted_permissions = Vec::new();
    let mut can_sync_managed_permissions = true;

    let known = load_cached_harmony_acl_permissions(package_name, Some(-1));
    let recent = load_cached_harmony_acl_permissions(package_name, None);
    if let Some(cached_permissions) = settled(recent, known.as_ref(), &required_permissions) {
        granted_permissions = cached_permissions;
    } else {
        match fetch_harmony_acl_permissions_from_agc(package_name) {
            Ok(Some(fetched)) => {
                granted_permissions = fetched.clone();
                persist_harmony_acl_permissions_cache(package_name, &fetched);
            }
            Ok(None) | Err(_) if known.is_some() => {
                granted_permissions = known.unwrap_or_default();
            }
            Ok(None) => {
                can_sync_managed_permissions = false;
                eprintln!(
                    "{} Harmony ACL approvals are not verified yet (no AGC credentials and no cached approvals).",
                    "Warning:".yellow()
                );
            }
            Err(err) => {
                can_sync_managed_permissions = false;
                eprintln!(
                    "{} Failed to verify Harmony ACL approvals from AGC: {}",
                    "Warning:".yellow(),
                    err
                );
            }
        }
    }

    let granted_set = granted_permissions
        .iter()
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty())
        .collect::<HashSet<_>>();

    let mut effective_permissions = Vec::new();
    let mut missing_permissions = Vec::new();
    for permission in required_permissions {
        if granted_set.contains(permission.as_str()) {
            effective_permissions.push(permission);
        } else {
            missing_permissions.push(permission);
        }
    }

    AclPermissionResolution {
        effective_permissions,
        missing_permissions,
        can_sync_managed_permissions,
    }
}

/// The approvals that need no question to AGC: a recent answer, or an older one that grants
/// everything. An older one that lacks something is asked for again, since it may have been
/// granted meanwhile.
fn settled(
    recent: Option<Vec<String>>,
    known: Option<&Vec<String>>,
    required: &[String],
) -> Option<Vec<String>> {
    recent.or_else(|| {
        known
            .filter(|granted| {
                required
                    .iter()
                    .all(|permission| granted.contains(permission))
            })
            .cloned()
    })
}

/// The cached approvals no older than `max_age` seconds: a day by default, any age below 0.
fn load_cached_harmony_acl_permissions(
    package_name: &str,
    max_age: Option<i64>,
) -> Option<Vec<String>> {
    let Ok(cache) = PermissionCache::load() else {
        return None;
    };
    cache.get(PermissionPlatform::Harmony, package_name, max_age)
}

fn persist_harmony_acl_permissions_cache(package_name: &str, permissions: &[String]) {
    let Ok(mut cache) = PermissionCache::load() else {
        return;
    };
    cache.set(PermissionPlatform::Harmony, package_name, permissions);
    let _ = cache.save();
}

fn fetch_harmony_acl_permissions_from_agc(package_name: &str) -> Result<Option<Vec<String>>> {
    let Some(resolved) = crate::resolver::try_resolve_harmony_agc()? else {
        return Ok(None);
    };
    let mut credentials = resolved.credentials;

    let client = AgcConnectClient::new();
    let token = client.ensure_valid_token(&credentials)?;
    let changed = credentials.token.as_ref().is_none_or(|old| {
        old.access_token != token.access_token || old.expires_at != token.expires_at
    });
    if changed && resolved.source == crate::resolver::AuthSource::Wallet {
        credentials.token = Some(token.clone());
        crate::wallet::Wallet::open()?
            .save_harmony_agc(&credentials)
            .context("Failed to persist refreshed AGC token")?;
    }

    let Some(app) = client.find_app_id_by_package_name(&token, package_name)? else {
        return Ok(Some(Vec::new()));
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for provision_type in [1, 2] {
        let profiles = client.query_profiles(&token, provision_type, Some(&app.app_id))?;
        for profile in profiles {
            for permission in profile.acl_permissions {
                let trimmed = permission.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let normalized = trimmed.to_string();
                if seen.insert(normalized.clone()) {
                    out.push(normalized);
                }
            }
        }
    }

    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::settled;

    #[test]
    fn an_old_answer_is_asked_again_only_while_an_approval_is_missing() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let required = names(&["a", "b"]);
        let (some, all) = (names(&["a"]), names(&["a", "b", "c"]));
        assert_eq!(
            settled(Some(some.clone()), Some(&some), &required),
            Some(some.clone())
        );
        assert_eq!(settled(None, Some(&some), &required), None);
        assert_eq!(settled(None, Some(&all), &required), Some(all.clone()));
        assert_eq!(settled(None, None, &required), None);
    }
}
