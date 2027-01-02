use crate::LxApp;
use crate::lxapp::DomainGrant;
use crate::lxapp::security::address_allowed;
use lingxia_host_config::network::ends_in_number;
use rong_rt::http::{HttpError, NetworkAccessGuard, Uri};
use std::future::Future;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::Arc;

struct LxAppNetworkAccessGuard {
    lxapp: Arc<LxApp>,
    shutdown: tokio::sync::watch::Receiver<bool>,
}

impl LxAppNetworkAccessGuard {
    fn check_session(&self) -> Result<(), HttpError> {
        if *self.shutdown.borrow() {
            return Err(HttpError::access_denied("The lxapp session has ended"));
        }
        Ok(())
    }
}

impl NetworkAccessGuard for LxAppNetworkAccessGuard {
    // A URL refusal also stops SSE reconnects after the session ends.
    fn check_access(&self, uri: &Uri) -> Result<(), HttpError> {
        self.check_session()?;
        check_policy(&self.lxapp, uri)
            .map(drop)
            .map_err(UrlCheckError::into_http_error)
    }

    fn check_resolved_address(&self, host: &str, address: IpAddr) -> Result<(), HttpError> {
        // The session can end while DNS is pending.
        self.check_session()?;
        let target = check_domain(&self.lxapp, host).map_err(HttpError::access_denied)?;
        check_resolved(&target, address, PRIVATE_DENIED).map_err(HttpError::access_denied)
    }
}

/// For a request the lxapp did not make, such as one the host's own media viewer sends for a URL
/// Logic already authorized: no plain text outside a dev session, and only public addresses.
struct PublicOnlyGuard {
    private_denial: &'static str,
}

impl NetworkAccessGuard for PublicOnlyGuard {
    fn check_access(&self, uri: &Uri) -> Result<(), HttpError> {
        if let Some(denied) = plain_text_denied(uri, crate::is_dev_session()) {
            return Err(HttpError::access_denied(denied));
        }
        let host = uri
            .host()
            .ok_or_else(|| HttpError::access_denied("URL has no host"))?;
        Target::check(host, crate::is_dev_session())
            .map(drop)
            .map_err(HttpError::access_denied)
    }

    fn check_resolved_address(&self, host: &str, address: IpAddr) -> Result<(), HttpError> {
        let target =
            Target::check(host, crate::is_dev_session()).map_err(HttpError::access_denied)?;
        check_resolved(&target, address, self.private_denial).map_err(HttpError::access_denied)
    }
}

/// [`PublicOnlyGuard`]: plain text only in a dev session, and only public addresses.
pub fn public_only_guard() -> Arc<dyn NetworkAccessGuard> {
    Arc::new(PublicOnlyGuard {
        private_denial: PRIVATE_DENIED,
    })
}

const PRIVATE_DENIED: &str = "List it in lingxia.yaml under privateNetwork.hosts. A guest grant also needs a matching name or '*.suffix'. '*' alone grants only public access.";
const LITERAL_DENIED: &str = "Network access denied: this IP literal is not allowed.";

fn refused_literal(address: IpAddr) -> String {
    log::warn!("Network access denied: IP literal {address}");
    LITERAL_DENIED.into()
}

fn refused(host: &str, why: &str) -> String {
    format!("Network access denied: '{host}': {why}")
}

fn is_private_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => ip.is_private() || matches!(ip.octets(), [100, 64..=127, ..]),
        IpAddr::V6(ip) => ip.is_unique_local(),
    }
}

const NUMERIC_HOST: &str =
    "Use a standard IP address or a domain name without a numeric last label.";

fn is_vpn_placeholder(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => matches!(v4.octets(), [198, 18 | 19, ..]),
        IpAddr::V6(v6) => matches!(
            v6.segments(),
            [0xfc00, 0..=0x3fff, ..] | [0xfdfe, 0xdcba, 0x9876, 0, ..]
        ),
    }
}

/// Only a name can use a VPN placeholder. Only a literal can be a dev fixture.
#[derive(Debug)]
pub(crate) enum Target<'a> {
    Literal(IpAddr),
    Name { host: &'a str, private: bool },
}

impl<'a> Target<'a> {
    fn check(host: &'a str, dev_session: bool) -> Result<Self, String> {
        let bare = host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host);
        if let Ok(address) = bare.parse::<IpAddr>() {
            if address_allowed(address, |ip| dev_session && !is_vpn_placeholder(ip)) {
                return Ok(Self::Literal(address));
            }
            return Err(refused_literal(address));
        }
        if ends_in_number(bare) {
            return Err(refused(host, NUMERIC_HOST));
        }
        if bare.is_empty() || bare.contains(':') || bare != host {
            return Err(refused(host, "Invalid network host."));
        }
        Ok(Self::Name {
            host,
            private: false,
        })
    }
}

fn check_resolved(
    target: &Target<'_>,
    address: IpAddr,
    private_denial: &str,
) -> Result<(), String> {
    let (host, private) = match *target {
        // An embedded IPv4 does not make two different literal endpoints identical.
        Target::Literal(ip) if ip.to_canonical() == address.to_canonical() => return Ok(()),
        Target::Literal(ip) => {
            log::warn!("Network access denied: unexpected address {address} for {ip}");
            return Err("Network access denied: address differs from IP literal.".into());
        }
        Target::Name { host, private } => (host, private),
    };
    if address_allowed(address, is_vpn_placeholder) {
        return Ok(());
    }
    let listable = address_allowed(address, |ip| {
        is_vpn_placeholder(ip) || is_private_address(ip)
    });
    if listable && private {
        return Ok(());
    }
    log::warn!("Network access denied: '{host}' resolves to {address}");
    if listable {
        Err(format!(
            "Network access denied: '{host}' resolves to a private address. {private_denial}"
        ))
    } else {
        Err(format!(
            "Network access denied: '{host}' resolves to a loopback or reserved address, which no lxapp may reach."
        ))
    }
}

pub(crate) fn check_domain<'a>(lxapp: &LxApp, host: &'a str) -> Result<Target<'a>, String> {
    let mut target = Target::check(host, crate::is_dev_session())?;
    let grant = lxapp.domain_grant(host);
    if lxapp.session.is_cancelled() || grant == DomainGrant::Denied {
        if let Target::Literal(address) = target {
            return Err(refused_literal(address));
        }
        return Err(format!(
            "Network access denied: domain '{host}' is not allowed by lxapp security policy"
        ));
    }
    if let Target::Name { private, .. } = &mut target {
        *private = grant == DomainGrant::HomeOrNamed
            && lingxia_host_config::app_config()
                .and_then(|config| config.private_network.as_ref())
                .is_some_and(|network| network.contains(host));
    }
    Ok(target)
}

fn check_policy<'a>(lxapp: &LxApp, uri: &'a Uri) -> Result<Target<'a>, UrlCheckError> {
    if let Some(denied) = plain_text_denied(uri, crate::is_dev_session()) {
        return Err(UrlCheckError::Denied(denied));
    }
    let host = uri
        .host()
        .ok_or_else(|| UrlCheckError::InvalidUrl("URL has no host".into()))?;
    check_domain(lxapp, host).map_err(UrlCheckError::Denied)
}

#[derive(Debug, Clone)]
pub enum UrlCheckError {
    InvalidUrl(String),
    Denied(String),
    ResolveFailed(String),
}

impl UrlCheckError {
    fn into_http_error(self) -> HttpError {
        match self {
            Self::Denied(message) => HttpError::access_denied(message),
            Self::InvalidUrl(message) | Self::ResolveFailed(message) => {
                HttpError::access_denied(format!("Network access denied: {message}"))
            }
        }
    }

    pub fn message(self) -> String {
        match self {
            Self::InvalidUrl(m) | Self::Denied(m) | Self::ResolveFailed(m) => m,
        }
    }
}

fn parse_url(url: &str) -> Result<Uri, UrlCheckError> {
    url.parse()
        .map_err(|_| UrlCheckError::InvalidUrl(format!("'{url}' is not a valid URL")))
}

/// Syntax and domain-allowlist check without DNS resolution (safe on JS threads).
pub fn check_url_policy(lxapp: &LxApp, url: &str) -> Result<(), UrlCheckError> {
    check_policy(lxapp, &parse_url(url)?).map(drop)
}

/// Check the URL policy and all DNS answers.
pub fn check_url_classified(lxapp: &LxApp, url: &str) -> Result<(), UrlCheckError> {
    resolve_allowed(lxapp, url).map(drop)
}

/// End a long-lived transport with the session that opened it.
pub async fn while_alive<F: std::future::Future>(app: &LxApp, future: F) -> Option<F::Output> {
    app.session.while_alive(future).await
}

/// Dial these addresses directly to avoid a second DNS lookup after validation.
pub fn resolve_allowed(lxapp: &LxApp, url: &str) -> Result<Vec<IpAddr>, UrlCheckError> {
    let uri = parse_url(url)?;
    let target = check_policy(lxapp, &uri)?;
    resolve_target(target, uri.port_u16().unwrap_or(0))
}

fn resolve_target(target: Target<'_>, port: u16) -> Result<Vec<IpAddr>, UrlCheckError> {
    let host = match target {
        Target::Literal(address) => return Ok(vec![address]),
        Target::Name { host, .. } => host,
    };
    let addresses: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|error| {
            UrlCheckError::ResolveFailed(format!("failed to resolve domain '{host}': {error}"))
        })?
        .map(|address| address.ip())
        .collect();
    if addresses.is_empty() {
        return Err(UrlCheckError::ResolveFailed(format!(
            "domain '{host}' resolved to no addresses"
        )));
    }
    check_answers(&target, &addresses)?;
    Ok(addresses)
}

fn check_answers(target: &Target<'_>, addresses: &[IpAddr]) -> Result<(), UrlCheckError> {
    for &address in addresses {
        check_resolved(target, address, PRIVATE_DENIED).map_err(UrlCheckError::Denied)?;
    }
    Ok(())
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

/// The lxapp's network policy for a request made on its behalf.
pub fn guard(lxapp: Arc<LxApp>) -> Arc<dyn NetworkAccessGuard> {
    Arc::new(LxAppNetworkAccessGuard {
        shutdown: lxapp.session.shutdown_signal(),
        lxapp,
    })
}

/// An inactive lxapp can resume public downloads only.
pub fn guard_for(appid: &str) -> Arc<dyn NetworkAccessGuard> {
    if let Some(app) = crate::lxapp::try_get(appid) {
        return guard(app);
    }
    Arc::new(PublicOnlyGuard {
        private_denial: "Private network access is unavailable because the lxapp is not running.",
    })
}

pub async fn scope_lxapp_network_access<F, T>(lxapp: Arc<LxApp>, future: F) -> T
where
    F: Future<Output = T>,
{
    let appid = lxapp.appid.clone();
    lingxia_transfer::scope_network_owner(
        &appid,
        rong_rt::http::scope_network_access_guard(guard(lxapp), future),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{
        LITERAL_DENIED, NUMERIC_HOST, Target, plain_text_denied, public_only_guard, refused,
        resolve_target,
    };

    #[test]
    fn private_names_accept_only_public_private_and_vpn_answers() {
        let host = "erp.corp.example.com";
        let listed = Target::Name {
            host,
            private: true,
        };
        let public = Target::check(host, false).unwrap();
        let public_ip = "1.1.1.1".parse().unwrap();
        let private_ip = "10.0.0.1".parse().unwrap();
        for ip in [
            "::ffff:8.8.8.8",
            "64:ff9b::8.8.8.8",
            "64:ff9b:1:808:8:800:101:101",
            "64:ff9b:1:808:8:800::",
            "64:ff9b:1::8.8.8.8",
            "64:ff9b:1:fffe::8.8.8.8",
            "2002:808:808::1",
        ] {
            let address = ip.parse().unwrap();
            assert!(crate::is_public_network_address(address), "{ip}");
            super::check_answers(&public, &[address]).unwrap();
        }
        for ip in [
            "10.0.0.0",
            "10.255.255.255",
            "172.16.0.0",
            "172.31.255.255",
            "192.168.0.0",
            "192.168.255.255",
            "100.64.0.0",
            "100.127.255.255",
            "fc00:4000::1",
            "fdff::1",
            "::ffff:192.168.2.3",
            "::ffff:100.64.1.2",
            "64:ff9b::192.168.2.3",
            "64:ff9b:1:c0a8:2:300:808:808",
            "64:ff9b:1:808:8:800:c0a8:203",
            "64:ff9b:1::10.0.0.1",
            "64:ff9b:1:a:0:1:101:101",
            "64:ff9b:1:0:a:0:101:101",
            "64:ff9b:1:a00:0:100::",
            "2002:c0a8:203::1",
        ] {
            let address = ip.parse().unwrap();
            assert!(!crate::is_public_network_address(address), "{ip}");
            super::check_answers(&listed, &[public_ip, address]).unwrap();
            let error = super::check_answers(&public, &[public_ip, address]).unwrap_err();
            assert_eq!(
                error.message(),
                "Network access denied: 'erp.corp.example.com' resolves to a private address. List it in lingxia.yaml under privateNetwork.hosts. A guest grant also needs a matching name or '*.suffix'. '*' alone grants only public access."
            );
        }
        for ip in [
            "0.0.0.0",
            "127.0.0.1",
            "169.254.1.1",
            "192.0.2.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.1.1",
            "64:ff9b::127.0.0.1",
            "64:ff9b:1:7f00:0:100:808:808",
            "64:ff9b:1:c000:2:100:808:808",
            "64:ff9b:1:808:8:800:7f00:1",
            "64:ff9b:1::",
            "2002:7f00:1::1",
            "2001:0:808:808::1",
            "2001:0:a00:1::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
        ] {
            let mixed = [public_ip, ip.parse().unwrap(), private_ip];
            assert!(!crate::is_public_network_address(mixed[1]), "{ip}");
            let error = super::check_answers(&listed, &mixed).unwrap_err();
            assert_eq!(
                error.message(),
                "Network access denied: 'erp.corp.example.com' resolves to a loopback or reserved address, which no lxapp may reach."
            );
        }
    }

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
    fn only_a_literal_can_be_a_dev_fixture() {
        for host in ["127.0.0.1", "192.168.1.10", "169.254.169.254", "[::1]"] {
            assert_eq!(Target::check(host, false).unwrap_err(), LITERAL_DENIED);
            assert!(matches!(Target::check(host, true), Ok(Target::Literal(_))));
        }
        for dev in [false, true] {
            assert!(Target::check("[2001:0:808:808::1]", dev).is_err());
            let target = Target::check("localhost", dev).unwrap();
            assert!(resolve_target(target, 80).is_err());
        }
    }

    #[test]
    fn a_vpn_placeholder_is_reached_by_name_only() {
        let guard = public_only_guard();
        for ip in [
            "198.18.0.0",
            "198.19.255.255",
            "fc00::",
            "fc00:3fff:ffff:ffff:ffff:ffff:ffff:ffff",
            "fdfe:dcba:9876::",
            "fdfe:dcba:9876:0:ffff:ffff:ffff:ffff",
        ] {
            let address = ip.parse().unwrap();
            guard
                .check_resolved_address("api.example.com", address)
                .unwrap();
            assert!(guard.check_resolved_address(ip, address).is_err(), "{ip}");
            let literal = if ip.contains(':') {
                format!("[{ip}]")
            } else {
                ip.to_owned()
            };
            let uri = format!("https://{literal}/").parse().unwrap();
            assert_eq!(
                guard.check_access(&uri).unwrap_err().message(),
                LITERAL_DENIED
            );
            assert_eq!(Target::check(&literal, true).unwrap_err(), LITERAL_DENIED);
        }
        for private in [
            "192.168.1.1",
            "10.0.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "::1",
            "fc00:4000::",
            "fc01::1",
            "fd00::1",
            "fdfe:dcba:9875:ffff:ffff:ffff:ffff:ffff",
            "fdfe:dcba:9876:1::",
        ] {
            let err = guard
                .check_resolved_address("api.example.com", private.parse().unwrap())
                .unwrap_err();
            assert!(!err.message().contains(private), "{err:?}");
        }
    }

    #[test]
    fn a_numeric_last_label_is_never_a_name() {
        let guard = public_only_guard();
        for host in [
            "198.18.1",
            "0x7f.1",
            "0177.01",
            "2130706433",
            "198.18.0.1.",
            "example.09",
            "example.0x",
            "example.0XfF.",
            "0xc6120001",
        ] {
            let uri = format!("https://{host}/").parse().unwrap();
            let err = guard.check_access(&uri).unwrap_err();
            assert_eq!(err.message(), refused(host, NUMERIC_HOST));
            for address in ["198.18.0.1", "fc00::1", "1.1.1.1"] {
                assert!(
                    guard
                        .check_resolved_address(host, address.parse().unwrap())
                        .is_err(),
                    "{host}"
                );
            }
        }
        for host in [
            "1.example.com",
            "example.com.",
            "example.0xg",
            "1.1.1.1",
            "[2606:4700:4700::1111]",
        ] {
            guard
                .check_access(&format!("https://{host}/").parse().unwrap())
                .unwrap();
        }
    }
}
