# Native extensions

A native extension is a Rust route crate other host apps link by depending on it. Its
`Cargo.toml` names it; the id is also its registry privilege class:

```toml
[package]
name = "foo-scanner"
version = "1.4.0"
links = "com.foo.scanner"            # must equal the id

[package.metadata.lingxia.extension]
id = "com.foo.scanner"               # reverse-DNS: two or more [a-z][a-z0-9-]* labels
# access = "granted"                 # only home and apps whose registry grant names the id
# access = "host"                    # only the apps each host names; see "Who may call it"

[dependencies]
lingxia = { version = "…", default-features = false }

[build-dependencies]
lingxia-native-codegen = "…"         # build.rs: lingxia_native_codegen::build()
```

`src/lib.rs` needs `lingxia::routes!()`. Every route is under the id's last label:
`scanner.scan`, not `scan.start`. A host links the extension by adding it to its host
crate's `[dependencies]` (a `[workspace.dependencies]` rename works) — no `host!` listing. Only
a direct dependency links; one reached through another crate is reported and left out.
A bundled lxapp gets clients for the extensions its host crate depends on directly. A
standalone lxapp inside a Cargo package gets clients for that package's direct extension
dependencies. The running host still has to link them and authorize the app.
The client names the extension's DTOs under its
namespace: `Options` is `ScannerOptions`; `ScannerOptions` stays.

## State: `Ext<T>`

```rust
pub struct Scanner { engine: Engine, platform: lingxia::PlatformChannel }

impl lingxia::Extension for Scanner {
    async fn activate(ctx: &lingxia::ExtensionContext) -> lingxia::Result<Self> {
        Ok(Scanner { engine: Engine::open(ctx.data_dir())?, platform: ctx.platform() })
    }
}

#[lingxia::native("scanner.scan")]
async fn scan(scanner: lingxia::Ext<Scanner>, input: ScanInput) -> lingxia::Result<Code> { … }
```

One `T` per extension serves every lxapp; another extension taking `Ext<T>` of the same type
gets its own. `activate` runs on first use (concurrent first calls share it; a failure fails
that call and the next retries). It is dropped when the last session that used it closes and
no call still holds it; keep anything that must outlive that in `ctx.data_dir()`. Its `Drop`
runs on a LingXia thread, and the next `activate` waits for it. `Ext<T>` is a build error on a `sync` route and
in a crate without `[package.metadata.lingxia.extension]`.

### From host code

Host Rust code, such as an agent, gets the same `T` the routes get. Give it a function in the
extension's own API rather than the id:

```rust
pub async fn open() -> lingxia::Result<lingxia::Ext<Scanner>> {
    lingxia::Ext::acquire(lingxia::extension_id!()).await
}
```

It holds the state until its last clone drops, as a session does. Host code is trusted: no
registry grant applies. An id the host does not link fails `E_NOT_FOUND`. Keep what host code
and lxapps may each reach apart inside `T` (a key per caller), since both share it.

## Platform side

`ctx.platform().call::<Out>("method", &input).await` sends JSON to the host app's module
for the id and awaits its answer; a refusal keeps that module's code. A call unanswered after
5 minutes fails `E_TIMEOUT`; `.within(Duration)` sets another deadline. Every platform has one
module shape — `id`, `call(method, payload, reply)`, run on the main thread (move slow work
off it); answer `reply.resolve(json)` or `reply.reject(code, message)` once, from any thread:

| Platform | Module | Registered by |
|---|---|---|
| Android | `com.lingxia.app.NativeExtensionModule` | `NativeExtensions.register(module)` before the first lxapp opens, e.g. in `Application.onCreate` |
| iOS, macOS | `NativeExtensionModule` (Swift, `@MainActor`) | `NativeExtensions.register(module)` before the first lxapp opens |
| HarmonyOS | `NativeExtensionModule` from `lingxia` | `NativeExtensions.register(module)` before the first lxapp opens |
| Windows | `lingxia_windows_sdk::NativeExtensionModule` (Rust) | `register_native_extension(module)` on the UI thread, before `start_default_host`/`init_runtime` |
| any, in Rust | `lingxia::extension_platform::handle(id, \|method, payload\| async { … })` | that call; it takes precedence over a module |

Without a module the call fails `E_NOT_SUPPORTED`. A reply released unanswered fails
`E_INTERNAL` at once on Apple and Windows; any other unanswered call fails `E_TIMEOUT` at its
deadline. When the Rust side gives up (its caller gone, or the deadline), the reply ignores later
answers and runs `reply.onCancel { … }` (Windows: `reply.on_cancel(…)`) once on the main thread:
dismiss the screen the call opened there.

## Who may call it

Only an lxapp whose `nativeExtensions` declares the extension may call its routes, home
included; declaring is not a grant. The registry then decides by privilege class
`com.foo.scanner`: allowed by default, always for home, and only with that class (or `*`)
when the registry grants the app privileges. `access = "granted"` (payments, identity)
refuses every app but home until the registry's grant for it names the id (or `*`): no
registry, no record and an unconstrained grant are all refused. Use `default` until the
registry serves privilege grants.

`access = "host"` is for an extension no lxapp should reach by default, such as one that runs
programs. Only the appIds the host crate's `Cargo.toml` names may call it, home included, and
the build fails until it names them (`[]` for nobody):

```toml
[package.metadata.lingxia.extension-apps]
"com.foo.runner" = ["com.example.agent"]
```

A denied route is absent: `E_NOT_FOUND`; the host log says whether the declaration or
the grant is missing.

## Requiring it from an lxapp

```json
"nativeExtensions": { "com.foo.scanner": "1.4" }
```

`major.minor`: the host must link the same major at that minor or later; under major 0, that
minor exactly. A downloaded package the host does not meet is refused with
`hostUpgradeRequired` and the installed version keeps running. `lingxia build` fails a bundled
lxapp whose host crate does not link what it needs, and an lxapp that calls a linked extension
(`native.scanner.…`) without requiring it, printing the entry to add.

An extension only some hosts link, such as a desktop-only one, names them:

```json
"nativeExtensions": { "com.foo.indexer": { "version": "1.2", "on": ["desktop"] } }
```

`on` takes `mobile` and `desktop`, as a tab's `showOn` does. Only those hosts must link it;
elsewhere the lxapp installs and the extension's calls fail `E_NOT_FOUND`, so check
`lx.host.info.formFactor` before calling. Link it per platform with a
`[target.'cfg(...)'.dependencies]` entry in the host crate.

## Testing

`lingxia::test_host!(foo_scanner)` calls the routes; `.with_permissions(..)` applies a
registry grant and `.named_for(id)` names the test app for an `access = "host"` extension.
Tests run on a fake platform: `lingxia::extension_platform::handle` stands in
for the platform module, and without it a platform call fails `E_NOT_SUPPORTED`.
`Ext::acquire` works in the same test once a `test_host!` or `test_store!` exists. A
`test_host!` session declares every extension; a `test_store!` package declares what its
`lxapp.json` does.

## Build errors

| Error | Fix |
|---|---|
| two `lingxia` crates in this host's dependency graph | Give the extension the host's `lingxia` (a `[patch]` for another source) |
| two crates … claim native extension `id` | Depend on one of them |
| `links = "<id>"` missing or different | Set it to the id |
| route `x.y` of native extension `com.foo.scanner` must be under `scanner.` | Rename the route |
| route `scanner.scan` is defined by both … | Depend on one of the two extensions, or rename the host's own route |
| route `x.y` takes `Ext<T>` but this crate declares no `[package.metadata.lingxia.extension]` | Declare the extension, or keep the state elsewhere |
| lxapp.json nativeExtensions: … is not `major.minor` | Write `"1.4"` |
