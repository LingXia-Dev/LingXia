# Native Extensions

> **Audience**: maintainers of native extension linking (`lingxia-native-codegen`, the `host!`
> macro), `Ext<T>` and route authorization in `lingxia-lxapp`, `nativeExtensions` install
> checks, the platform channel, and the CLI's extension checks.

## 1. Mental Model

An extension is a route crate with an id. Cargo is the package manager and the linker: a host
links an extension by depending on it, and nothing else names it. Three facts follow the id:
the routes it registers, the registry privilege class that gates them, and the line an lxapp
requires in `nativeExtensions`.

## 2. Registration

- The extension's build script reads `[package.metadata.lingxia.extension]` and prints
  `cargo::metadata=lingxia_extension_{id,version,lib,package,routes,access}`. Cargo forwards it only
  to direct dependents, as `DEP_<LINKS>_LINGXIA_EXTENSION_*`, so `links` must equal the id.
- Every route of an extension lives under the last label of its id (`scanner.*` for
  `com.foo.scanner`); its build refuses another. A host's build script refuses a route two
  linked extensions, or one and the host itself, define, naming both: the registry would
  otherwise panic at startup, and a host cannot rename a dependency's route.
- A dependent's build script turns those into `__lingxia_extensions::{install, LINKED}`. It
  resolves renamed dependencies from the dependent's `Cargo.toml` and, for `workspace = true`,
  the workspace root's `[workspace.dependencies]`; the crate path is the dependency key. An
  extension's own `LINKED` also carries itself.
- `__lingxia_install_routes` (from `host!` and from `routes!()`) installs the crate's routes,
  then, in a `host!` crate, its extensions', and registers `LINKED`; `test_host!`/`test_store!`
  call it, so tests see the same table as an app. The install check reads that table. A
  `routes!()` crate does not chain: an extension it depends on links only if the host depends
  on it too.
- `links` doubles as the uniqueness check: two crates claiming one id, or two `lingxia` crates
  (the facade is `links = "lingxia"`), fail resolution. The CLI's pre-build `cargo tree` names
  both cases.
- `build()` refuses a route taking `Ext<T>` in a crate that declares no extension, and one
  taking `LogicFunction` in a crate that declares one; at run time `LogicFunction` refuses an
  extension route too.
- The merged client names every DTO of an extension under its namespace, PascalCased
  (`Options` → `ScannerOptions`; a name already under it is kept), and rewrites every type in
  that crate that names it. The name depends on that extension alone, so linking another
  never renames it. A DTO name two other crates define with different shapes is still
  qualified `<Package><Name>` in every crate after the lxapp's own; within one crate a
  conflict is an error.

## 3. Authorization

An extension route's effective policy carries its id and its `access`. `authorize` admits the
audience, then requires the caller's live session to declare the id in its `nativeExtensions`,
then asks it for the privilege class named by the id. Declaring is a precondition, never a
grant: otherwise a package could authorize itself. The declaration comes from the manifest
alone; a test session is marked to declare every id (`declare_every_extension_for_test`), never
by its bundle source, since production registers synthetic lxapps too (the built-in browser).
Under `access = "default"`, the registry privilege model: default allow, home implicit, a grant
restricts. Under `access = "granted"`, only home, or an app whose registry grant's privilege
allowlist names the id (or `*`). Everything else is refused: no provider, no record, a record
without permissions, a failed or timed-out lookup with no standing grant, and a grant that
leaves privileges unconstrained. There is no host opt-out. Under `access = "host"`, for an
extension that hands out the machine (running programs), only the appIds the host crate names
in `[package.metadata.lingxia.extension-apps]`: neither home nor any registry grant stands in
for being named, since both are decided outside the build that chose to link it. The extension
publishes its `access` to its dependents (`lingxia_extension_access`), so the host's build
refuses a missing entry, and one for an extension of another access, which would keep nobody
out; `install()` hands the names to `name_extension_apps` before any session exists. One
published without `access` predates it and is `default`; an unknown one fails the build. A pending or closed session holds
nothing either way. A call refused for want of the declaration or of the privilege class
logs which, once per app, id and reason, naming whether the grant must name the id; a refusal
for the audience, a closed session or a pending grant logs nothing. Logging sits in the call
path beside `authorize`, which stays side-effect free. Dispatch and the Ready schema both go
through `authorize`, so they cannot disagree.

## 4. `Ext<T>`

- One state per `(extension id, TypeId)`, host-wide, created by `T::activate` on first use
  under a `OnceCell`; a failed activation leaves the cell empty for the next call. Keying by
  id keeps another extension's `Ext<T>` of the same type from configuring this one's.
- Each `(appid, session)` that acquires the state is recorded. Session close releases it. On
  the last release the cell moves to a `Weak` the next acquire re-adopts while an in-flight
  call or a held `Ext` still references it. A cancelled session cannot acquire.
- One extension never has two live `T`. Each activation registers a signal under the states
  lock and waits for every earlier one still open. `T` lives in an owner that holds its
  signal; whichever reference drops last (a closing session, a route's task, an `acquire`
  holder), the owner hands `T` and the signal to a `lingxia-extension-drop` thread, which
  closes the signal after `T::drop`. A failed or cancelled activation closes its signal at
  once. If the thread cannot be spawned, `T` drops in place and the signal still closes after.
  The last reference is never dropped under the states lock.
- Invocations carry the extension id from the route wrapper; `Ext<T>` outside an extension
  route is `E_INVALID_STATE` (the build already refuses it), and on a `sync` route a compile
  error (activation awaits).
- Host code holds a state through `Ext::acquire(id)`: a user like a session, released when the
  `Arc` holder shared by that handle's clones drops. Its data directory is
  the host's, which `set_runtime` records apart from the platform; a test session records one
  without installing a platform, since a process-wide platform makes every later test in that
  binary call into the host (an Apple stub aborts). It refuses an id the host does not link,
  so a typo is an error rather than a second state. `lingxia::extension_id!()` is the
  `LINGXIA_EXTENSION_ID` the extension's build script sets.

## 5. Install Compatibility

`nativeExtensions` is validated with the manifest: an id of two or more `[a-z][a-z0-9-]*`
labels, a `major.minor[.patch]` line, either alone or as `{ version, on }` with `on` a
non-empty list of host classes (`mobile`, `desktop`: `HostClass`, the runner's override
included). An entry whose `on` excludes the running host's class binds nothing there. The CLI
validates the same shape on every lxapp build through
`lingxia_native_codegen::extension::requirement_entry` and checks each platform against the
class its builds report. The runtime and the CLI implement the id, line and met rule apart (no
small crate both may depend on owns lxapp manifest rules); each crate's tests check its own
against every row of `contracts/native-extensions/requirements.json`, so add a case there. It also refuses an lxapp whose own sources call `native.<last label>`
of a linked extension the lxapp does not require: a text match outside `mocks/`, which a
destructured access escapes. Met means the same major at that
minor or later; under major 0 that minor exactly, as Cargo reads 0.x. The downloaded-update
path checks it against the linked table and refuses with 6002 (`hostUpgradeRequired`); the
previous install stays, and a first install returns the refusal rather than a missing bundle.
Opening a bundled or installed app repeats the extension check before user code runs.
An OTA-managed app can [stage a repair without a live session](update-pipeline.md#release-activation-and-recovery).

## 6. Platform Channel

- `lingxia-platform::extension_channel::call` first asks the Rust handlers
  (`extension_platform::handle`, one per id); otherwise it parks a oneshot under a call id and
  delivers the call to the platform's module registry: Android JNI to `NativeExtensions.call`,
  Apple swift-bridge to `NativeExtensions.call`, HarmonyOS the
  TSFN to `nativeExtensionCall`, Windows the registry's task queue drained by a message-only window that
  `lingxia-windows-sdk`'s `init_runtime` makes on the thread that pumps the message loop (only
  a wake-up message crosses, never a pointer). Each registry runs the module on the main (UI)
  thread. The Windows registry is a thread-local of the first thread to register or bind, so
  modules need not be `Send`; registering on another thread is refused, and so is binding
  there once modules exist, so a host registers before `init_runtime`. Hosts on no other OS
  have no registry.
- Answers come back through `resolve`/`reject` (JNI, swift-bridge, N-API) from any thread; a
  reply object answers once.
- Every call has a deadline (`PlatformChannel` defaults to 5 minutes, as platform sides are
  mostly screens the user works through; `.within` changes it). Past it the call fails
  `E_TIMEOUT` and is forgotten, so an unanswered call never outlives its deadline with its task,
  lxapp and `Ext<T>`.
- A delivered call that ends unanswered, its future dropped or past its deadline, is cancelled
  once: the call guard removes the pending entry under the lock an answer also takes, so exactly
  one of answer and cancel wins. Neither a call whose delivery failed nor a Rust handler's is
  cancelled (the handler's future is just dropped). The cancel goes Android JNI to
  `NativeExtensions.cancel(J)V`, Apple swift-bridge to `NativeExtensions.cancel(call_id:)`,
  HarmonyOS the TSFN to `nativeExtensionCancel`, Windows a `Cancel` task on the queue. Each
  reaches the main (UI) thread behind the call it cancels.
- Each registry tracks the reply of every open call by call id and forgets it on answer or
  cancel, so the table stays bounded. A cancel marks the reply answered (later answers are
  no-ops and never cross the FFI) and runs its `onCancel` handler on the main thread at most
  once; a handler registered after the cancel is posted there. Swift's table holds replies
  weakly, so `deinit` still refuses; a cancelled reply is answered, so neither `deinit` nor
  Windows `Drop` refuses it.
- Delivery never leaves a Java exception pending: a throw is cleared and becomes `E_INTERNAL`.
  On Windows a module panic is caught on the UI thread and becomes `E_INTERNAL`.
- A reply released unanswered refuses at once with `E_INTERNAL` on Windows (`Drop`) and Apple
  (`deinit`). Kotlin and ArkTS have no sound release hook (finalizers may never run), so there
  the deadline reports it.
- Reserved, not built: platform-to-Rust events as `platform.subscribe(method, input) ->
  Stream`, on the same call table, the module's reply `emit(json)`-ing many times before
  `resolve`/`reject`, and the same forget on drop. `NativeExtensionReply` stays single-shot,
  and modules never construct a reply, so a multi-shot reply can be added without breaking
  them.

## 7. Invariants

- Only direct dependencies link. The CLI reports an extension reached transitively and names
  the dependency that pulls it in.
- An extension's routes are never listed in `host!`; listing is for plain route crates.
- An extension's routes are under the last label of its id.
- The id is the privilege class verbatim; renaming an id is a new extension.
