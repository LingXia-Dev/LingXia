use super::registry;
use super::security::{NetworkSecurity, normalize_security_privilege_id};
use crate::provider::{LxAppChannel, LxAppPermissions, lxapp_registry_provider};
use lingxia_host_config::network::normalize_trusted_domain;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

const PERMISSION_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DomainGrant {
    Denied,
    Wildcard,
    HomeOrNamed,
}

enum PrivilegePolicy {
    Unrestricted,
    Allowlist(BTreeSet<String>),
}

/// What applies to this instance. Default is deny, which only a pending or
/// unintelligible answer ever resolves to.
#[derive(Default)]
struct HostGrant {
    network: NetworkSecurity,
    privileges: PrivilegePolicy,
    /// The host's own home app, which holds every class it is never granted.
    home: bool,
}

impl Default for PrivilegePolicy {
    fn default() -> Self {
        Self::Allowlist(BTreeSet::new())
    }
}

impl HostGrant {
    /// Public network and every privilege class.
    fn unrestricted() -> Self {
        let mut network = NetworkSecurity::new();
        network.set_domains(&["*".to_string()]);
        Self {
            network,
            privileges: PrivilegePolicy::Unrestricted,
            home: false,
        }
    }

    fn home() -> Self {
        Self {
            home: true,
            ..Self::unrestricted()
        }
    }

    fn allows_privilege(&self, privilege: &str) -> bool {
        match &self.privileges {
            PrivilegePolicy::Unrestricted => true,
            PrivilegePolicy::Allowlist(granted) => {
                granted.contains("*") || granted.contains(privilege)
            }
        }
    }

    /// Home, or a grant whose allowlist names `privilege` (or `*`); neither no grant nor one
    /// leaving privileges unconstrained holds it.
    fn grants_privilege(&self, privilege: &str) -> bool {
        self.home
            || matches!(&self.privileges, PrivilegePolicy::Allowlist(granted)
                if granted.contains("*") || granted.contains(privilege))
    }
}

/// One decision per instance, taken from the app's registry record.
///
/// Nothing restricts an app except a grant the registry actually returned: no
/// provider, no record, a registry that cannot be reached, and a record with no
/// grant all leave it unrestricted. A pending decision denies until it lands.
pub(super) struct HostPermissions {
    receiver: watch::Receiver<Option<Arc<HostGrant>>>,
}

impl Default for HostPermissions {
    fn default() -> Self {
        Self::resolved(HostGrant::default())
    }
}

impl HostPermissions {
    fn resolved(grant: HostGrant) -> Self {
        let (_, receiver) = watch::channel(Some(Arc::new(grant)));
        Self { receiver }
    }

    /// Home, and every app neither the registry nor the product's declaration for a bundled
    /// guest constrains, run unrestricted.
    ///
    /// The pre-open status gate has usually just refreshed this record, so the
    /// grant is on hand and the instance starts already decided — no request of
    /// its own, and no window where a page paints before the answer.
    pub(super) fn start(appid: &str, channel: LxAppChannel, trusted_home: bool) -> Self {
        if trusted_home {
            return Self::resolved(HostGrant::home());
        }
        if lxapp_registry_provider().is_none() {
            return Self::resolved(grant_from(with_declared_network(appid, None)));
        }
        if let Some(cached) = registry::cached_grant(appid, channel) {
            return Self::resolved(grant_from(with_declared_network(appid, cached)));
        }
        Self::query(appid, channel)
    }

    #[cfg(any(test, feature = "testing"))]
    pub(super) fn granted(permissions: LxAppPermissions) -> Self {
        Self::resolved(grant_from(Some(permissions)))
    }

    pub(super) fn query(appid: &str, channel: LxAppChannel) -> Self {
        let (sender, receiver) = watch::channel(None);
        let appid = appid.to_string();
        std::mem::drop(crate::executor::spawn(async move {
            let grant = tokio::select! {
                _ = sender.closed() => return,
                result = resolve(&appid, channel, PERMISSION_TIMEOUT) => result,
            };
            sender.send_replace(Some(Arc::new(grant)));
        }));
        Self { receiver }
    }

    pub(super) fn is_ready(&self) -> bool {
        self.receiver.borrow().is_some()
    }

    pub(super) async fn wait_ready(&self) {
        let mut receiver = self.receiver.clone();
        // A provider panic closes the channel; the unresolved state still denies.
        let _ = receiver.wait_for(Option::is_some).await;
    }

    pub(super) fn domains(&self) -> Vec<String> {
        self.receiver
            .borrow()
            .as_ref()
            .map(|grant| grant.network.domains())
            .unwrap_or_default()
    }

    pub(super) fn domain_grant(&self, domain: &str, dev_session: bool) -> DomainGrant {
        let current = self.receiver.borrow();
        let Some(grant) = current.as_ref() else {
            return DomainGrant::Denied;
        };
        match grant.network.domain_grant(domain, dev_session) {
            DomainGrant::Wildcard if grant.home => DomainGrant::HomeOrNamed,
            decision => decision,
        }
    }

    pub(super) fn allows_privilege(&self, privilege: &str) -> bool {
        self.receiver
            .borrow()
            .as_ref()
            .is_some_and(|grant| grant.allows_privilege(privilege))
    }

    pub(super) fn grants_privilege(&self, privilege: &str) -> bool {
        self.receiver
            .borrow()
            .as_ref()
            .is_some_and(|grant| grant.grants_privilege(privilege))
    }
}

/// Resolves a snapshot a test deliberately left pending.
#[cfg(all(test, not(windows)))]
pub(crate) struct DeferredGrant(watch::Sender<Option<Arc<HostGrant>>>);

#[cfg(all(test, not(windows)))]
impl DeferredGrant {
    /// Land the decision, as the registry lookup would.
    pub(crate) fn resolve(&self, permissions: Option<LxAppPermissions>) {
        self.0.send_replace(Some(Arc::new(grant_from(permissions))));
    }
}

#[cfg(all(test, not(windows)))]
impl HostPermissions {
    /// A snapshot that has not landed, plus the handle that lands it.
    pub(crate) fn deferred() -> (Self, DeferredGrant) {
        let (sender, receiver) = watch::channel(None);
        (Self { receiver }, DeferredGrant(sender))
    }
}

/// A registry that answers too slowly is no more evidence than one that cannot
/// be reached: the app keeps its standing grant, or none.
async fn resolve(appid: &str, channel: LxAppChannel, timeout: Duration) -> HostGrant {
    let permissions =
        match tokio::time::timeout(timeout, registry::resolve_grant(appid, channel)).await {
            Ok(permissions) => permissions,
            Err(_) => {
                crate::warn!("Registry grant lookup timed out for {}", appid).with_appid(appid);
                registry::standing_grant(appid, channel)
            }
        };
    grant_from(with_declared_network(appid, permissions))
}

/// The framework's own lxapps whose reach it fixes rather than leaving to each product.
const SYSTEM_NETWORK: &[(&str, &[&str])] = &[
    // Terminal settings fetches the Windows ConPTY package and nothing else. In China NuGet
    // redirects to its host there.
    (
        super::TERMINAL_SETTINGS_APP_ID,
        &["api.nuget.org", "nuget.azure.cn"],
    ),
];

fn declared_network(appid: &str) -> Option<Vec<String>> {
    if let Some((_, hosts)) = SYSTEM_NETWORK.iter().find(|(id, _)| *id == appid) {
        return Some(hosts.iter().map(|host| host.to_string()).collect());
    }
    lingxia_host_config::guest_network(appid).map(<[String]>::to_vec)
}

/// An lxapp the registry leaves unconstrained reaches only the hosts declared for it (by
/// the framework for its own lxapps, by the product for a bundled guest); a registry grant
/// that names hosts stands.
fn with_declared_network(
    appid: &str,
    permissions: Option<LxAppPermissions>,
) -> Option<LxAppPermissions> {
    apply_declared(declared_network(appid).as_deref(), permissions)
}

fn apply_declared(
    declared: Option<&[String]>,
    permissions: Option<LxAppPermissions>,
) -> Option<LxAppPermissions> {
    let Some(declared) = declared else {
        return permissions;
    };
    match permissions {
        Some(permissions) if permissions.network.is_some() => Some(permissions),
        other => Some(
            other
                .unwrap_or_else(LxAppPermissions::all)
                .with_network(declared),
        ),
    }
}

/// A grant the registry did return but we cannot read is the one answer that
/// denies: the server asserted a policy, and guessing at it would widen the app
/// past what it asked for.
fn grant_from(permissions: Option<LxAppPermissions>) -> HostGrant {
    let Some(permissions) = permissions else {
        return HostGrant::unrestricted();
    };
    match approve(permissions) {
        Ok(grant) => grant,
        Err(reason) => {
            crate::warn!("Permissions denied: invalid lxapp grant ({})", reason);
            HostGrant::default()
        }
    }
}

fn approve(permissions: LxAppPermissions) -> Result<HostGrant, &'static str> {
    let mut network = NetworkSecurity::new();
    match permissions.network {
        None => network.set_domains(&["*".to_string()]),
        Some(granted) => {
            let granted_domains = granted
                .trusted_domains
                .iter()
                .map(|domain| normalize_trusted_domain(domain).ok_or("invalid host"))
                .collect::<Result<Vec<_>, _>>()?;
            network.set_domains(&granted_domains);
        }
    }

    let privileges = match permissions.privileges {
        None => PrivilegePolicy::Unrestricted,
        Some(granted) => PrivilegePolicy::Allowlist(
            granted
                .granted
                .iter()
                .map(|privilege| {
                    if privilege == "*" {
                        Ok("*".to_string())
                    } else {
                        normalize_security_privilege_id(privilege).ok_or("invalid privilege id")
                    }
                })
                .collect::<Result<BTreeSet<_>, _>>()?,
        ),
    };

    Ok(HostGrant {
        network,
        privileges,
        home: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declared_guest_network_narrows_only_what_the_registry_leaves_open() {
        let declared = ["api.example.com".to_string()];
        let narrowed = grant_from(apply_declared(Some(&declared), None));
        assert!(
            narrowed
                .network
                .is_domain_allowed_in("api.example.com", false)
        );
        assert!(
            !narrowed
                .network
                .is_domain_allowed_in("other.example.com", false)
        );
        assert!(narrowed.allows_privilege("downloads"));

        let registry = Some(LxAppPermissions::network(["registry.example.com"]));
        let kept = grant_from(apply_declared(Some(&declared), registry));
        assert!(
            kept.network
                .is_domain_allowed_in("registry.example.com", false)
        );
        assert!(!kept.network.is_domain_allowed_in("api.example.com", false));

        let open = grant_from(apply_declared(None, None));
        assert!(
            open.network
                .is_domain_allowed_in("anything.example.com", false)
        );
    }

    #[test]
    fn terminal_settings_reaches_only_the_conpty_package_host() {
        let grant = grant_from(with_declared_network("app.lingxia.terminal-settings", None));
        assert!(grant.network.is_domain_allowed_in("api.nuget.org", false));
        assert!(grant.network.is_domain_allowed_in("nuget.azure.cn", false));
        assert!(!grant.network.is_domain_allowed_in("www.nuget.org", false));
        assert!(!grant.network.is_domain_allowed_in("example.com", false));
    }

    fn grant(domains: &[&str]) -> LxAppPermissions {
        LxAppPermissions::network(domains.iter().copied())
    }

    #[test]
    fn a_network_grant_is_the_allowlist() {
        let full = approve(LxAppPermissions::all()).unwrap();
        assert!(full.network.is_domain_allowed_in("api.example.com", false));
        assert!(full.allows_privilege("downloads"));

        let covering = approve(grant(&["*.example.com"])).unwrap();
        assert!(
            covering
                .network
                .is_domain_allowed_in("api.example.com", false)
        );
        assert!(!covering.network.is_domain_allowed_in("other.org", false));
        assert!(covering.allows_privilege("downloads"));

        let named = approve(grant(&["api.example.com"])).unwrap();
        assert!(named.network.is_domain_allowed_in("api.example.com", false));
        assert!(
            !named
                .network
                .is_domain_allowed_in("other.example.com", false)
        );
        assert!(named.allows_privilege("automation"));
    }

    #[test]
    fn an_unconstrained_half_stays_unrestricted() {
        let network_only = approve(LxAppPermissions::network(["api.example.com"])).unwrap();
        assert!(
            network_only
                .network
                .is_domain_allowed_in("api.example.com", false)
        );
        assert!(network_only.allows_privilege("downloads"));
        assert!(network_only.allows_privilege("automation"));

        let privileges_only = approve(LxAppPermissions::privileges(["downloads"])).unwrap();
        assert!(
            privileges_only
                .network
                .is_domain_allowed_in("api.example.com", false)
        );
        assert!(privileges_only.allows_privilege("downloads"));
        assert!(!privileges_only.allows_privilege("automation"));

        let none = approve(
            LxAppPermissions::network(std::iter::empty::<String>())
                .with_privileges(std::iter::empty::<String>()),
        )
        .unwrap();
        assert!(!none.network.is_domain_allowed_in("api.example.com", false));
        assert!(!none.allows_privilege("downloads"));
    }

    #[test]
    fn a_privilege_allowlist_is_the_grant() {
        let extra = approve(LxAppPermissions::privileges(["downloads"])).unwrap();
        assert!(extra.allows_privilege("downloads"));
        assert!(!extra.allows_privilege("automation"));
        let star = approve(LxAppPermissions::privileges(["*"])).unwrap();
        assert!(star.allows_privilege("downloads"));
        assert!(star.allows_privilege("automation"));
    }

    #[test]
    fn a_malformed_grant_is_refused_whole() {
        assert!(approve(grant(&["https://api.example.com"])).is_err());
        assert!(approve(grant(&["*", "https://api.example.com"])).is_err());
        assert!(approve(LxAppPermissions::privileges(["Downloads!"])).is_err());
    }

    #[test]
    fn no_grant_allows_and_an_unreadable_one_denies() {
        let unconstrained = grant_from(None);
        assert!(
            unconstrained
                .network
                .is_domain_allowed_in("api.example.com", false)
        );
        assert!(unconstrained.allows_privilege("automation"));
        // Loopback is not "public network" and stays out of a dev session.
        assert!(
            !unconstrained
                .network
                .is_domain_allowed_in("127.0.0.1", false)
        );

        let unreadable = grant_from(Some(grant(&["https://api.example.com"])));
        assert!(
            !unreadable
                .network
                .is_domain_allowed_in("api.example.com", false)
        );
        assert!(!unreadable.allows_privilege("downloads"));
    }

    #[test]
    fn home_and_a_registry_free_host_are_unrestricted() {
        for permissions in [
            HostPermissions::start("host-selected-home", LxAppChannel::Release, true),
            HostPermissions::start("guest", LxAppChannel::Release, false),
        ] {
            assert!(permissions.is_ready());
            assert!(permissions.domain_grant("api.example.com", false) != DomainGrant::Denied);
            assert!(permissions.allows_privilege("downloads"));
            assert!(permissions.allows_privilege("automation"));
        }
    }

    #[test]
    fn a_class_is_granted_only_to_home_or_a_grant_naming_it() {
        let home = HostPermissions::start("host-selected-home", LxAppChannel::Release, true);
        assert!(home.grants_privilege("com.foo.pay"));
        // No registry, no grant for the app, or a grant leaving privileges unconstrained: the
        // class is allowed by default but never granted.
        let no_registry = HostPermissions::start("guest", LxAppChannel::Release, false);
        let no_grant = HostPermissions::resolved(grant_from(None));
        let unconstrained = HostPermissions::granted(LxAppPermissions::all());
        for ungranted in [&no_registry, &no_grant, &unconstrained] {
            assert!(ungranted.allows_privilege("com.foo.pay"));
            assert!(!ungranted.grants_privilege("com.foo.pay"));
        }
        let granted = |privileges: &[&str]| {
            HostPermissions::granted(LxAppPermissions::privileges(privileges.iter().copied()))
                .grants_privilege("com.foo.pay")
        };
        assert!(granted(&["com.foo.pay"]));
        assert!(granted(&["*"]));
        assert!(!granted(&["downloads"]));
    }

    #[test]
    fn pending_and_abandoned_snapshots_deny() {
        let (sender, receiver) = watch::channel(None);
        let permissions = HostPermissions { receiver };
        assert!(!permissions.is_ready());
        assert!(permissions.domain_grant("api.example.com", false) == DomainGrant::Denied);
        assert!(!permissions.allows_privilege("downloads"));
        assert!(permissions.domains().is_empty());
        drop(sender);
        block_on(permissions.wait_ready());
        assert!(!permissions.is_ready());
        assert!(permissions.domain_grant("api.example.com", false) == DomainGrant::Denied);
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }
}
