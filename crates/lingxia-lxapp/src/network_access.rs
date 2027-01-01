use crate::{LxApp, is_public_network_address};
use rong_rt::http::{HttpError, NetworkAccessGuard, Uri};
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::sync::Arc;

struct LxAppNetworkAccessGuard {
    lxapp: Arc<LxApp>,
}

impl NetworkAccessGuard for LxAppNetworkAccessGuard {
    // The policy here; the address the connector actually connects to is judged below, so
    // a name that resolves publicly now and privately a moment later never reaches the LAN.
    fn check_access(&self, uri: &Uri) -> Result<(), HttpError> {
        check_policy(&self.lxapp, uri)?;
        check_literal_target(uri)
    }

    fn check_resolved_address(&self, host: &str, address: IpAddr) -> Result<(), HttpError> {
        check_resolved(host, address)
    }
}

/// For a request the lxapp did not make, such as one the host's own media viewer sends for a URL
/// Logic already authorized: no plain text outside a dev session, and only public addresses.
struct PublicOnlyGuard;

impl NetworkAccessGuard for PublicOnlyGuard {
    fn check_access(&self, uri: &Uri) -> Result<(), HttpError> {
        if let Some(denied) = plain_text_denied(uri, crate::is_dev_session()) {
            return Err(HttpError::access_denied(denied));
        }
        check_literal_target(uri)
    }

    fn check_resolved_address(&self, host: &str, address: IpAddr) -> Result<(), HttpError> {
        check_resolved(host, address)
    }
}

/// [`PublicOnlyGuard`]: plain text only in a dev session, and only public addresses.
pub fn public_only_guard() -> Arc<dyn NetworkAccessGuard> {
    Arc::new(PublicOnlyGuard)
}

/// An IP literal never meets the resolver, so it is judged here.
fn check_literal_target(uri: &Uri) -> Result<(), HttpError> {
    let host = uri.host().unwrap_or_default();
    let unbracketed = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    match unbracketed.parse::<IpAddr>() {
        Ok(address) => check_resolved(host, address),
        Err(_) => Ok(()),
    }
}

/// Whether `host` may be reached at `address`. VPNs that resolve names themselves answer with
/// placeholders from 198.18.0.0/15, a range no network routes: such a name goes out through the
/// VPN. The address written out stays refused.
fn is_reachable(host: &str, address: IpAddr) -> bool {
    let is_placeholder = || {
        matches!(address, IpAddr::V4(v4)
            if u32::from(v4) >> 17 == u32::from(Ipv4Addr::new(198, 18, 0, 0)) >> 17)
            && host.trim_matches(['[', ']']).parse::<IpAddr>().is_err()
    };
    is_public_network_address(address) || is_placeholder()
}

fn check_resolved(host: &str, address: IpAddr) -> Result<(), HttpError> {
    if is_reachable(host, address) || is_dev_fixture_target(host, crate::is_dev_session()) {
        return Ok(());
    }
    Err(HttpError::access_denied(format!(
        "Network access denied: domain '{host}' resolves to non-public address {address}"
    )))
}

/// Scheme, domain grant and session: everything but where the host resolves to.
fn check_policy(lxapp: &LxApp, uri: &Uri) -> Result<(), HttpError> {
    if let Some(denied) = plain_text_denied(uri, crate::is_dev_session()) {
        return Err(HttpError::access_denied(denied));
    }
    let Some(host) = uri.host() else {
        return Err(HttpError::access_denied(
            "Network access denied: URL has no host",
        ));
    };

    if lxapp.session.is_cancelled() || !lxapp.is_domain_allowed(host) {
        return Err(HttpError::access_denied(format!(
            "Network access denied: domain '{host}' is not allowed by lxapp security policy"
        )));
    }
    Ok(())
}

/// [`check_policy`] and where the host resolves to now, for a fetcher that resolves on its own.
fn check(lxapp: &LxApp, uri: &Uri) -> Result<(), HttpError> {
    check_policy(lxapp, uri)?;
    let host = uri.host().unwrap_or_default();
    ensure_public_target(
        host,
        uri.port_u16().unwrap_or(0),
        is_dev_fixture_target(host, crate::is_dev_session()),
    )
}

#[derive(Debug, Clone)]
pub enum UrlCheckError {
    InvalidUrl(String),
    Denied(String),
    ResolveFailed(String),
}

impl UrlCheckError {
    pub fn message(self) -> String {
        match self {
            Self::InvalidUrl(m) | Self::Denied(m) | Self::ResolveFailed(m) => m,
        }
    }
}

/// Syntax and domain-allowlist check without DNS resolution (safe on JS threads).
pub fn check_url_policy(lxapp: &LxApp, url: &str) -> Result<(), UrlCheckError> {
    let uri: Uri = url
        .parse()
        .map_err(|_| UrlCheckError::InvalidUrl(format!("'{url}' is not a valid URL")))?;
    if let Some(denied) = plain_text_denied(&uri, crate::is_dev_session()) {
        return Err(UrlCheckError::Denied(denied));
    }
    let Some(host) = uri.host() else {
        return Err(UrlCheckError::InvalidUrl("URL has no host".to_string()));
    };
    if lxapp.session.is_cancelled() || !lxapp.is_domain_allowed(host) {
        return Err(UrlCheckError::Denied(format!(
            "Network access denied: domain '{host}' is not allowed by lxapp security policy"
        )));
    }
    Ok(())
}

/// Full network-access check (syntax, domain allowlist, and public-IP DNS check)
/// with distinct error kinds for invalid URLs, policy denials, and DNS failures.
pub fn check_url_classified(lxapp: &LxApp, url: &str) -> Result<(), UrlCheckError> {
    resolve_allowed(lxapp, url).map(drop)
}

/// End a long-lived transport with the session that opened it.
pub async fn while_alive<F: std::future::Future>(app: &LxApp, future: F) -> Option<F::Output> {
    app.session.while_alive(future).await
}

/// Dial these addresses directly to avoid a second DNS lookup after validation.
pub fn resolve_allowed(lxapp: &LxApp, url: &str) -> Result<Vec<IpAddr>, UrlCheckError> {
    check_url_policy(lxapp, url)?;
    let uri: Uri = url
        .parse()
        .map_err(|_| UrlCheckError::InvalidUrl(format!("'{url}' is not a valid URL")))?;
    let host = uri.host().unwrap_or_default();
    let unbracketed = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let port = uri.port_u16().unwrap_or(0);
    let addresses: Vec<IpAddr> = if let Ok(address) = unbracketed.parse() {
        vec![address]
    } else {
        (unbracketed, port)
            .to_socket_addrs()
            .map_err(|error| {
                UrlCheckError::ResolveFailed(format!("failed to resolve domain '{host}': {error}"))
            })?
            .map(|address| address.ip())
            .collect()
    };
    if addresses.is_empty() {
        return Err(UrlCheckError::ResolveFailed(format!(
            "domain '{host}' resolved to no addresses"
        )));
    }
    if is_dev_fixture_target(host, crate::is_dev_session()) {
        return Ok(addresses);
    }
    if let Some(address) = addresses
        .iter()
        .copied()
        .find(|address| !is_reachable(host, *address))
    {
        return Err(UrlCheckError::Denied(format!(
            "Network access denied: domain '{host}' resolves to non-public address {address}"
        )));
    }
    Ok(addresses)
}

/// The guard's verdict for a URL fetched outside the host HTTP client, such as
/// by a native media player. It holds when called: that fetcher resolves the
/// host and follows redirects on its own, unguarded.
pub fn check_url(lxapp: &LxApp, url: &str) -> Result<(), HttpError> {
    let uri: Uri = url.parse().map_err(|_| {
        HttpError::access_denied(format!("Network access denied: '{url}' is not a valid URL"))
    })?;
    check(lxapp, &uri)
}

/// Plain `http`/`ws` only reaches a dev session's servers: anywhere else a network on the way can
/// read or rewrite what the lxapp receives, and the host caches some of it.
fn plain_text_denied(uri: &Uri, dev_session: bool) -> Option<String> {
    let scheme = uri.scheme_str()?;
    if dev_session || !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("ws")) {
        return None;
    }
    Some(format!(
        "Network access denied: {scheme}:// is refused outside a dev session; use {}://",
        if scheme.eq_ignore_ascii_case("ws") {
            "wss"
        } else {
            "https"
        }
    ))
}

/// A dev-session fixture is reached by IP literal, where there is no DNS step
/// for anyone to rebind. Relaxing on that alone keeps the guard doing its real
/// job: a *domain* the lxapp trusts that resolves into the LAN stays refused,
/// in a dev session as much as in a release build.
///
/// Testing `is_domain_allowed` here instead would be tautological — the caller
/// has already proven it — and would switch the guard off for every trusted
/// domain whenever a dev session is attached.
fn is_dev_fixture_target(host: &str, dev_session: bool) -> bool {
    if !dev_session {
        return false;
    }
    host.strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host)
        .parse::<IpAddr>()
        .is_ok()
}

/// Rejects a host that resolves to a non-public address, so a trusted public
/// domain cannot be rebound onto the user's own network. `allow_private` is the
/// dev-session fixture case, where the target is a literal address.
fn ensure_public_target(host: &str, port: u16, allow_private: bool) -> Result<(), HttpError> {
    let unbracketed = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    let addresses: Vec<IpAddr> = if let Ok(address) = unbracketed.parse() {
        vec![address]
    } else {
        (unbracketed, port)
            .to_socket_addrs()
            .map_err(|error| {
                HttpError::access_denied(format!(
                    "Network access denied: failed to resolve domain '{host}': {error}"
                ))
            })?
            .map(|address| address.ip())
            .collect()
    };
    if addresses.is_empty() {
        return Err(HttpError::access_denied(format!(
            "Network access denied: domain '{host}' resolved to no addresses"
        )));
    }
    if allow_private {
        return Ok(());
    }
    if let Some(address) = addresses
        .into_iter()
        .find(|address| !is_reachable(host, *address))
    {
        return Err(HttpError::access_denied(format!(
            "Network access denied: domain '{host}' resolves to non-public address {address}"
        )));
    }
    Ok(())
}

/// The lxapp's network policy for a request made on its behalf.
pub fn guard(lxapp: Arc<LxApp>) -> Arc<dyn NetworkAccessGuard> {
    Arc::new(LxAppNetworkAccessGuard { lxapp })
}

/// [`guard`] by appid; [`public_only_guard`] for an lxapp that is not running.
pub fn guard_for(appid: &str) -> Arc<dyn NetworkAccessGuard> {
    crate::lxapp::try_get(appid).map_or_else(public_only_guard, guard)
}

pub async fn scope_lxapp_network_access<F, T>(lxapp: Arc<LxApp>, future: F) -> T
where
    F: Future<Output = T>,
{
    let appid = lxapp.appid.clone();
    lingxia_transfer::scope_network_owner(
        &appid,
        rong_rt::http::scope_network_access_guard(
            Arc::new(LxAppNetworkAccessGuard { lxapp }),
            future,
        ),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{ensure_public_target, is_dev_fixture_target, is_reachable, plain_text_denied};

    #[test]
    fn plain_text_reaches_only_a_dev_session() {
        let uri = |url: &str| url.parse::<super::Uri>().unwrap();
        assert!(plain_text_denied(&uri("http://cdn.example.com/a.png"), false).is_some());
        assert!(plain_text_denied(&uri("ws://chat.example.com/"), false).is_some());
        assert!(plain_text_denied(&uri("https://cdn.example.com/a.png"), false).is_none());
        assert!(plain_text_denied(&uri("wss://chat.example.com/"), false).is_none());
        assert!(plain_text_denied(&uri("http://127.0.0.1:8117/"), true).is_none());
    }

    #[test]
    fn rejects_private_and_loopback_literal_targets() {
        assert!(ensure_public_target("127.0.0.1", 80, false).is_err());
        assert!(ensure_public_target("169.254.169.254", 80, false).is_err());
        assert!(ensure_public_target("[::1]", 80, false).is_err());
    }

    #[test]
    fn rejects_a_name_that_resolves_to_loopback() {
        assert!(ensure_public_target("localhost", 80, false).is_err());
    }

    #[test]
    fn a_vpn_placeholder_is_reached_by_name_only() {
        let ip = |address: &str| address.parse().unwrap();
        assert!(is_reachable("api.example.com", ip("198.18.0.91")));
        assert!(is_reachable("api.example.com", ip("198.19.255.255")));
        assert!(!is_reachable("198.18.0.91", ip("198.18.0.91")));
        for private in [
            "192.168.1.1",
            "10.0.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "::1",
        ] {
            assert!(!is_reachable("api.example.com", ip(private)), "{private}");
        }
    }

    #[test]
    fn accepts_public_literal_targets() {
        assert!(ensure_public_target("1.1.1.1", 443, false).is_ok());
        assert!(ensure_public_target("[2606:4700:4700::1111]", 443, false).is_ok());
    }

    #[test]
    fn only_a_literal_address_counts_as_a_dev_fixture() {
        // The fixture case: an address, so no name to rebind.
        assert!(is_dev_fixture_target("127.0.0.1", true));
        assert!(is_dev_fixture_target("[::1]", true));
        assert!(is_dev_fixture_target("192.168.1.10", true));
        // A trusted domain keeps the guard even in a dev session, or a name
        // that resolves into the LAN would reach it.
        assert!(!is_dev_fixture_target("cn.bing.com", true));
        assert!(!is_dev_fixture_target("localhost", true));
        // And a release build never relaxes at all.
        assert!(!is_dev_fixture_target("127.0.0.1", false));
    }

    #[test]
    fn a_permitted_dev_fixture_passes_the_rebinding_guard() {
        assert!(ensure_public_target("127.0.0.1", 8117, true).is_ok());
        // The metadata endpoint is reachable too, which is why the caller must
        // only pass true for a host the lxapp's own policy already trusts.
        assert!(ensure_public_target("169.254.169.254", 80, true).is_ok());
    }
}
