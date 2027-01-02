use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PrivateNetwork {
    /// Lowercase DNS names or `*.example.com` patterns allowed to resolve to private addresses.
    pub hosts: Vec<String>,
}

impl PrivateNetwork {
    pub fn validate(&self) -> Result<(), String> {
        validate_hosts(&self.hosts, "privateNetwork.hosts", false)
    }

    pub fn contains(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.hosts.iter().any(|entry| matches_name(entry, &host))
    }
}

pub fn validate_guest_network(hosts: &[String], field: &str) -> Result<(), String> {
    validate_hosts(hosts, field, true)
}

fn validate_hosts(hosts: &[String], field: &str, guest: bool) -> Result<(), String> {
    for entry in hosts {
        if guest && (entry == "*" || entry.parse::<IpAddr>().is_ok()) {
            continue;
        }
        let name = entry.strip_prefix("*.").unwrap_or(entry);
        if !name.contains('.')
            || (!guest && name.ends_with(".local"))
            || name.ends_with(".localhost")
            || ends_in_number(name)
            || normalize_trusted_domain(entry).as_ref() != Some(entry)
        {
            let expected = if guest {
                "a lowercase DNS name, '*.example.com', an IP address or '*'"
            } else {
                "a lowercase DNS name or '*.example.com'. IP addresses, .local names and the bare wildcard '*' are not allowed"
            };
            return Err(format!(
                "{field}: invalid host '{entry}', expected {expected}"
            ));
        }
    }
    Ok(())
}

pub fn matches_name(entry: &str, host: &str) -> bool {
    entry == host
        || entry
            .strip_prefix('*')
            .is_some_and(|suffix| suffix.starts_with('.') && host.ends_with(suffix))
}

// System resolvers can interpret abbreviated, octal and hexadecimal hosts as IPv4.
pub fn ends_in_number(host: &str) -> bool {
    let last = host
        .trim_end_matches('.')
        .rsplit('.')
        .next()
        .unwrap_or_default();
    if let Some(hex) = last.strip_prefix("0x").or_else(|| last.strip_prefix("0X")) {
        return hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    !last.is_empty() && last.bytes().all(|b| b.is_ascii_digit())
}

pub fn normalize_trusted_domain(domain: &str) -> Option<String> {
    let host = domain.trim().trim_end_matches('.');
    if host == "*" {
        return Some(host.into());
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(ip.to_string());
    }
    let name = host.strip_prefix("*.").unwrap_or(host);
    if name != host && !name.contains('.') {
        return None;
    }
    let valid = name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    valid.then(|| host.to_ascii_lowercase())
}
