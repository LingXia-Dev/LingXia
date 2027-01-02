# Permissions

What an lxapp may reach (network hosts) and use (privilege classes). `lxapp.json`
never declares them; the app registry does, on the same record as the app's name and
status. A bundled guest's hosts may also be fixed in `lingxia.yaml`:
`resources.bundles[].permissions.network: [api.example.com]`, used when the registry
leaves its network unconstrained. OS permissions (camera, location)
stay on platform flows. Session classes (Control app vs guest) are separate:
[Control app](../app/control-app.md).

## Model

- **Default allow.** Without a grant an lxapp has the public network, and the registry
  refuses it no privilege class (`downloads`, `automation`, `host`, …). That
  covers no provider, an unknown app, an unreachable registry, and a record
  without `permissions`.
- **A grant restricts.** Each half (`network`, `privileges`) is independent:
  unconstrained keeps the default, `[]` denies it, `["*"]` allows the public
  network or all privilege classes.
- **The Control app** is never looked up; the host vouched for it by loading it.
  A package `appId` cannot claim Control app trust. The Runner's project is a guest,
  even in the Control app slot.
- **Three privileges need more.** `downloads`, `automation` and `host` also need the native
  grant `AppResourceGrant::Downloads`, `Automation` or `AutomationHost`, which the product's
  [`issue_app_resource_grants`](./development.md#host-addon) issues; without it the call is
  refused. Downloads: only `lx.network.download(url, { to: "downloads" })`; app-owned
  downloads need only the network.
- **The microphone has no default.** With `capabilities.audioRecord`
  ([project](../app/project.md#capabilities)) the Control app records; a guest needs a
  grant that names the `microphone` privilege (or `*`), or its id in that list.
  The same grant lets its `<webview>` pages take the microphone.
- **Private addresses** require a match in the host's `privateNetwork.hosts` in
  `lingxia.yaml`. The Control app needs only that match. A guest's grant must
  also name the host exactly or by `*.suffix`. Use `["*", "erp.corp.example.com"]`
  for the public network plus that listed host. An absent grant or `["*"]`
  alone grants only public access. Every DNS answer must pass. The list admits RFC 1918,
  `100.64.0.0/10` and IPv6 ULA, never loopback, link-local or reserved addresses.
  Test listed names in the host's own `lingxia dev` session. For a local fixture,
  grant its literal IP and use it in a dev session.
- TLS for guarded requests trusts public CAs only. A company CA fails.
  `<video>` and `<webview>` check the grant but never the address. Audio checks
  the address once before handing the URL to the player.
- Whatever the grant, plain `http://` and `ws://` work only in a dev session; a
  release refuses them, so serve resources over https.

## Implement the registry

Register once before SDK initialization, for example in
`HostAddon::install_logic_extensions` (not `start_services`). The pre-open
status check already fetches the record, so a grant costs no extra request.

```rust
use lingxia::provider::{
    BoxFuture, LxAppChannel, LxAppPermissions, LxAppRegistryInfo, LxAppRegistryProvider,
    LxAppRegistryRequest, ProviderError, register_lxapp_registry_provider,
};

struct ProductRegistry;

impl LxAppRegistryProvider for ProductRegistry {
    fn fetch_registry_info<'a>(
        &'a self,
        app: LxAppRegistryRequest<'a>,
    ) -> BoxFuture<'a, Result<Option<LxAppRegistryInfo>, ProviderError>> {
        Box::pin(async move {
            if app.appid != "com.example.reader" || app.channel != LxAppChannel::Release {
                return Ok(None);
            }
            Ok(Some(LxAppRegistryInfo {
                name: Some("Reader".to_string()),
                // Restrict hosts; privileges stay at the default (unrestricted).
                permissions: Some(LxAppPermissions::network(["api.example.com"])),
                ..Default::default()
            }))
        })
    }
}

struct AppHostAddon;

impl lingxia::HostAddon for AppHostAddon {
    fn install_logic_extensions(&self) {
        register_lxapp_registry_provider(Box::new(ProductRegistry));
    }
}
```

- Answer per app **and per channel**: a draft is not the release the grant was
  written for.
- Build answers with `LxAppPermissions::all()`, `network([...])`,
  `privileges([...])`, and chain `with_network` / `with_privileges`.
- Use lowercase names or `*.example.com` without a scheme, path or port.
  A guest grant may include `*` alongside names, including `.local` names.
  One invalid entry invalidates the grant and denies the app.
- Scope lookups to the host account or tenant; an app id is not a credential.
- Lookups time out after five seconds and must be safe to cancel. A failed
  lookup (error or timeout) keeps the last grant, or the default; `Ok(None)`
  (no record) is the default.
- The grant is fixed per instance. Recreate the instance to apply a change;
  native code that serves its own content can await
  `LxApp::wait_permissions_ready()` (it also completes on denial).
