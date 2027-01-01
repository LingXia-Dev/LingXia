# Dev sessions

For contributors changing `lingxia dev`, the session broker, or `lxdev`
transport. The usage contract is
[`docs/skill/cli/lingxia.md`](../skill/cli/lingxia.md#lingxia-dev),
[`docs/skill/cli/lxdev.md`](../skill/cli/lxdev.md), and
[auto-reload](../skill/cli/dev-reload.md). How mocks and
scenario functions reach a companion is [companion-protocol.md](companion-protocol.md).

A `lingxia dev` session builds a project, launches a host or Runner, and serves
it bundles and commands over a dev WebSocket. `lxdev` finds sessions through a
per-user broker. Invariants:

- A session is registered exactly as long as its process lives.
- A session builds and serves only from its own directory; `dist/` belongs to
  `lingxia build`.
- Shared build products are replaced by rename and read under a lock, so a
  session never reads half of one.
- Every non-loopback dev listener enforces mutual authentication (Ed25519 CLI
  identity + HMAC device token); desktop, Runner, and simulators stay loopback-only.
  They are not a remote machine-management API.
- Bundle sync never runs on a UI thread, and every sync has an overall deadline
  (3 s prefetch for paired mobile builds, on the launch's `LINGXIA_DEV_HOST`
  address first, else the last-known one).
- Dev Logic waits for the connection's mocks only when paired or on a loopback
  dev session; an unpaired mobile dev build starts without waiting 30 s.

## Registration

Owned by `lingxia-control-protocol`.

Each session registers with a per-user local broker and keeps that connection
open; the broker drops the session when the connection closes. `lxdev` queries
the broker, which is why it works from any directory and why crashed sessions
need no pruning. A broker from a different CLI build is replaced before a new
session registers (its sessions re-register), and a session that cannot
register under its `--name` fails to start instead of running unnamed.

The broker is a Unix socket (`$LINGXIA_HOME/broker.sock`, default
`~/.lingxia`, mode 0600) or a per-user named pipe on Windows whose name carries
a hash of `LINGXIA_HOME`. A socket path past the platform limit (103 bytes on
macOS) is an error naming it. `lxdev` must run with the same `LINGXIA_HOME` to
find those sessions.

`LINGXIA_RUNNER_INSTANCE` gives a CLI build its own broker
(`broker-<instance>.sock`, or a suffixed pipe): sessions of an export or a
second checkout register there, the build check replaces only that broker,
and `lxdev` reaches them with the same variable or `--instance <name>`.
Without it every build shares the default broker, and a different build
replaces it.

Broker replacement runs before registering and, with `--name`, before the
build: the broker answers `info` with its build identity (CLI version,
executable path, executable mtime at start) and live session count. A mismatched idle broker is asked to
`shutdown`, which it obeys only with no session registered (the check holds
the session lock); a busy one is terminated by the pid `info` reported, and
its sessions' registration threads reconnect a second later and
re-register; one that does not answer `info` is found by a process scan
(`<lingxia*> dev-broker`, same user). The current build is spawned right
after and must answer `info` as this build. If replacing fails, `--name`
makes it an error; after registering, the session lists the broker and fails
if its record lacks the name.

A host session lists the lxapps `lingxia dev --session` attached to it (app id
and directory) in `attached.json` in its output, rewritten on each attach and
detach. `list_sessions` fills each record's `attached` from that file; it is
never part of the broker record, so a broker of any build serves it and the
broker protocol needs no request for it. The resolver counts an attached
lxapp's directory as the session's, so `lxdev` run there reaches it.

A session record's name and build are optional, and the record keeps fields a
build does not know, so a broker passes newer fields through. An older broker
that drops them is why a named session verifies its registration.

### Selection and lifecycle

One session resolver serves every command. A printed hint uses the shortest
selector that resolves back to the same session from the same directory (none, name, target, `target@dir-name`,
`target@path`). Printed hints (a failed spec's `Rerun:` line, the stop
command) therefore never carry a session id.

`lingxia dev` starts and stops sessions; `lxdev` never starts one.

- `lingxia dev --background` spawns the owner
  (`lingxia dev …` minus `--background`/`--json`, its own process group,
  output appended to `.lingxia/background/dev-<ms>.log`) and polls for a
  session of this project registered after the spawn that is ready: its
  runtime is connected and has reported `presented` (the launch face lifted,
  the first window appeared, or the tray-only launch page loaded hidden), or has
  been connected for 60 s without it. The owner exiting, the timeout
  (1800 s) or Ctrl-C ends the wait: the owner's
  process tree is terminated unless it already exited, and the error carries
  the log path and its last 30 non-empty lines.
- `lingxia dev stop [SESSION]`: no session or no match is
  "nothing to stop" (exit 0); an ambiguous selector is an error with the
  candidate table, as are a broker that cannot be queried and a session that
  will not die.

## Preflight

Owned by the CLI's `preflight` module; `dev` and `build` run it before any build step.
For every path bundle and path-configured system lxapp the target platforms build, it
runs `lingxia:prepare`, then `npm install` in each npm root (the lxapp, or the npm
workspace listing it) whose `node_modules/.package-lock.json` is missing or older than
`package.json`/`package-lock.json`, reporting every failed folder in one error. In a
LingXia source tree, or for a project whose `node_modules/@lingxia/*` links into one, it
installs `packages/` and builds each workspace member whose `dist` is older than its
sources, then the members depending on it. A source-tree host build also generates the
gitignored SDK resources (icons from `design/icons/svg`, strings from `i18n/`) for
Android, Apple and HarmonyOS when missing or stale. Each root is checked once per
process, so watcher rebuilds skip it.

The watcher's warm-ups (priming each built lxapp's page compiler, the first type-check
of each lxapp) wait until the runtime reports `presented`, or 30 s after it connects,
and run one at a time: they must not compete with the app's launch for the CPU.

## Session files

All under the project's `.lingxia/`.

| Path | Holds | Lifetime |
| --- | --- | --- |
| `dev/sessions/<session id>/` | `build/<appId>`, its `.gpu-inputs.json`, `.webview-inputs.json` and `.logic-inputs.json` records, and the manifests, snapshots and blobs under `lxapp/` | Removed when the session ends; at start, a directory whose owner (pid and start time) is proven gone is removed, one with no readable owner is reported and left. |
| `dev/embed/<profile>/<appId>/entry` | An embedded lxapp's build with its inputs records and an input hash | Shared across sessions; replaced by rename under an exclusive lock, copied under a shared one. |
| `dev/runner[-<instance>].pid`, `.owner` | The macOS Runner slot: pid, and owner session pid and start time | Per project and instance. |
| `i18n/dev`, `i18n/build` | Compiled i18n, one copy per mode: content-named directories and a `current` file naming one | Replaced by rename. |

A host session builds each embedded lxapp into its own `build/<appId>` and
copies that into the host's assets (a prebuilt bundle is copied from its
`dist/`). The embed cache key hashes the bundle tree, the linked `@lingxia/*`
packages (source exports, compiler entry points and `dist`, excluding nested
`node_modules`, `.git` and `.lingxia`), the CLI build, the clients generated
from the native routes, and the files the three inputs records name outside
the bundle; a session whose inputs match copies the entry and its records
instead of building. A record never names a file of the session's own folder:
that folder goes with the session, and the entry would never match again. The
GPU record plans GPU hot swaps. The WebView and Logic records plan WebView page reloads: a debug
session rebuilds only the pages whose files changed, in place (chunks are
content-named and never deleted, so the other pages keep theirs), then each
page loads its HTML again, keeping Logic and its `data`. A file Logic, a GPU
page or no page compiles, or any `.json`, takes the full rebuild. A full
rebuild restarts the app only when its dist hash differs from the one the app
last synced (at launch, a restart, or a swap or page reload every page took);
an app owing a reload (stale) or whose sync is unknown (a deferred or failed
restart) always restarts.

Outside its roots the watcher hears exactly the files the last build's three
records list (GPU pages, Logic, WebView pages), a linked package's `dist`
included; `node_modules`, `.lingxia` and the lxapp's own outputs stay unheard.
A save under the `src/` of a workspace member whose build output a record
lists rebuilds that member and its dependents (`npm run build`) once the saves
settle; the rewritten files it ships are then the apps' edit, and stamp it built.

The warm page compiler checks the `@lingxia/view` engine before each compile:
one whose fingerprint moved (a regenerated contract, a new `compiler/` source)
restarts it, a stale checkout engine being rebuilt first, so a page never
carries the contract of the engine the session started with. A session's full
rebuild rebuilds a stale checkout engine the same way; `lingxia build` and
`package` refuse it with the `npm run prepare` hint.

A new session ends only a leftover Runner whose owner is gone; while the owner
lives it refuses before building, naming that session. Takeover within one
instance tells the old session who replaced it. Runner data lives under
`<project id>[-<instance>]`, so two projects under one instance stay separate.

## Transport

Desktop and Runner dev WebSockets are loopback-only. Physical mobile devices
(iOS, Android, HarmonyOS) use the pairing model: the CLI owns a long-term
Ed25519 identity (`$LINGXIA_HOME/dev/identity`) and a paired-device table
(`$LINGXIA_HOME/dev/devices.json`), advertises `_lingxia-dev._tcp` via mDNS
(`cli`, `host`, `project`, `v`, `pair`), and enforces mutual authentication
(Ed25519 signature + HMAC-SHA256 device token) on both WebSocket and HTTP
bundle endpoints (`X-LingXia-*` headers; `?token=` is rejected). Local builds
bake a single-use bootstrap token in `app.json` (`devPairing`); `--no-build`
launches inject one over USB (`lxDevBootstrap`, iOS `LX_DEV_BOOTSTRAP`), and an
iOS local build's launch injects the baked one again with the Mac's addresses
(`LINGXIA_DEV_HOST`), as `<token>.<cli_key>`: the app
pins that key as it pins a paired CLI's and refuses a bootstrap without one,
so a LAN peer cannot stand in for the CLI; wireless prebuilt hosts display a 2-minute 6-digit PIN on
the phone that the developer enters in the CLI (`lingxia dev pair` or
`lingxia dev -p <platform>`, SPAKE2, max 3 attempts). When `pair` flips from `0`
to `1`, the mDNS advertiser re-registers under a `-pair` suffix so mobile OS
browsers emit a fresh `serviceFound` event. One session binds one device at a
time. The LAN address skips VPN and container ranges (`LINGXIA_DEV_HOST`
overrides).

Dev is IPv4 only: the mobile listener binds `0.0.0.0` (never `[::]`, which
would also listen on the machine's public IPv6 address and is v6-only on
Windows), the CLI advertises an IPv4 `ip=`, and phones dial IPv4 addresses.
A session listening past loopback mints a
session token: a plain `Hello` (`lxdev`, a controller) must come from loopback
and carry it, because `adb reverse`/`hdc rport` make every app on the phone
loopback too. `ws_url` in the session record carries the token. The phone
acts on `revoked` only after verifying the challenge against a CLI key it
already trusted; the CLI sends no revoke before the challenge.

Android and HarmonyOS runtimes send an `app_state` event
(`{"foreground": bool}`) on connect and on each change. While it reports
background, the server fails a relayed call with `app_in_background` once it
has waited 5 s from the call's start or the move to the background, whichever
is later. A test cancel is answered at once and held until the app reports
foreground; a disconnect releases its run. Other hosts send none and keep the
plain timeout. Without this a call to a backgrounded app would wait out the
120 s command timeout; 5 s is long enough for a spec that leaves the app and
comes back on purpose.

A 40 MiB limit bounds every dev WebSocket message: a test poll can carry
24 MiB of base64 artifacts plus an 8 MiB result, and a 16 MiB attachment does
not fit in 16 MiB once base64-encoded. The relay and the CLI receiver share
the limit.

A WebSocket that is read again after a read timeout runs over `dev_session::DevSocket`: on
Windows a timed `recv` can fail with data already taken.

## Dialog operator

`session.operator.*` is answered by the session itself and never relayed:
each method is accepted only from the peer `methods::session::operator::PEERS`
names, before its params are read. A runtime's request carries the
connection it came in on and is answered on that one only; `ensure` is
served only to a connection that came through the session's `adb reverse`
(loopback), so from the phone the operator drives. An Android session with a USB phone owns one
operator (`commands/dev/operator/`). It starts on first use, never from
`doctor`, and never builds inside a verb's wait: the APK builds in the
background when the session starts. An iOS session has one too, for `lxdev`
only; its runner builds in the background on the first verb.

- lxdev verbs run one at a time, from admission through the device call to
  publishing their refs. `lxdev host system` holds the operator until 60 s
  after its last verb; then the phone's UiAutomation is free again.
- A runtime's `ensure` names a run: one this session did not admit is
  `system_run_unknown`; the app only reaches it after declaring
  `systemDialogs.shown`, and a replaced connection's `ensure` is stale. The
  hold is reserved before anything waits, tied to the run and the runtime
  connection, so a second run is `busy` at once; each caller waits under its
  own ticket, and one that gives up removes only its own. If no caller got
  the hold, the lxdev hold it displaced comes back with its idle release, or
  the backend stops. The run's terminal, the connection dropping or being
  replaced, or the session stopping ends it, even mid-start; a release names
  the run and its connection, so an old caller never ends a newer hold. A
  start runs against its caller's deadline. While it is held, lxdev verbs and a client's
  `session.system.answer` are refused `system_operator_reserved`.
- On `lingxia dev stop` the operator and the adb reverse rule go together,
  inside the 5 s the stop waits: the operator closes the socket under a
  blocked verb (which fails at once), closes stdin, kills the `adb shell`
  after 1 s and removes its forward meanwhile, all within 2.5 s; the reverse
  removal beside it has the same bound. No device call or stop runs under the lifecycle lock.
  The stdin closing ends the device process however the CLI exits.

Invariants are in `system-dialogs.md`.

## Bundle sync

Owned by `lingxia` (`devtool` feature).

A dev host pulls a changed lxapp bundle as one zstd archive,
`lxapp/<id>/bundle/<distHash>.tar.zst`: pages repeat the UI runtime, so 6.5 MB
of pages travel as about 0.3 MB. A delta of up to 4 files (a hot swap), or a
server that answers 404, goes file by file.

| Where | Deadline |
| --- | --- |
| Pre-init pull off the UI thread (called by the Android and Apple entry points before init) | 60 s |
| Sync inside init without a pre-init pull, or a dev restart | 10 s |
| An open waiting for its app's sync | 2 s, then the installed bundle; the sync finishes in the background |

Init adopts the pre-init outcome without fetching again. Syncing on the main
thread can hold it past Android's 5 s input timeout, and the ANR dialog then
takes focus from every spec.

The fonts of a theme travel by content. An lxapp's are in its bundle, put there before its theme. The host's
are fetched from `/__lingxia/dev/host-font/<sha256>.<ttf|otf>` when a pushed host theme names one the device
lacks; pages draw in the system's font until all of them are here. What the product's theme names no more goes
once after that, so a second save during a transfer takes nothing away. A Runner finds those of its first theme beside
`host-theme.json`.

A dev restart (`lxdev app restart`, a rebuild) is in place: Logic and the
manifest restart and every page reloads its module in a fresh page context,
while the app session, its page instances and the View worker's isolate are
reused.

## Mock readiness

Owned by `lingxia-network-dev`; the gate is a Logic-side wait installed by
automation.

The host awaits the context-bound gate under session liveness before
evaluating the Logic bundle. A failed gate tears the context down before any
user module runs; a module that throws while the bundle evaluates is logged
and the context is kept.

The gate belongs to the dev connection, not to whether an app has handlers. A
configured dev endpoint starts it pending (home Logic may start before
HostAddon services dial the bridge), and the bridge marks it pending before its
first connection attempt. A failed attempt or disconnect releases it so the
app can launch offline; a successful connection starts a fresh gate. After
every app's mock load has settled, the dev server sends
`session.network.mock.ready`, also when there are no mocks. After a failed
load that app runs without mocks, except under `--mock all`: there it holds
`ready` back, so Logic stays gated until a save loads cleanly. The dev server loads a
selection record even for apps with zero handlers, and a removed `mocks/`
sends `session.network.mock.unload`; the session's selection stays, so
`--mock all` never falls through to real I/O once the app has it: from the
first load or `ready`, and a reconnecting app applies the last session's
`--mock` by itself until then. Logic that started without the mocks reloads at the next
`ready`, but never under a live test run: `ready` then answers `reloadOwed`,
and the server asks again when the run ends and before the next one starts.

A load is one step of the session's mock state: it waits for a mock change to
finish, and one that a save caused waits for a running test to end and for an
app to come back from the background. An attached lxapp's handlers load before
it opens and go when it is detached. Until a new connection has its loads and
the Logic they restarted, a mock change and a test start wait; while loads are
missing under `--mock all`, a test start is refused. A test start whose client
gave up keeps mock changes back until the app has answered it. A connected app
says which run it has (`session.test.active`): what another left is dropped.
When the connection drops, the handlers and the session's selections go;
a running test's own `--mock` stays, as the run may outlive the connection.

Once the server has answered this process, the startup deadline is a 30 s
idle window: the connection and each `mock.load` re-arm it, so it bounds a
stalled server, not the number of apps, and expiry refuses Logic. A server
that has not answered holds Logic only 3 s (the paired prefetch's window),
then Logic starts offline with a warning: a first attempt can block without
failing (an unreachable host, or iOS resolving a `.local` host only after the
local-network prompt is answered), and an app must neither die nor show a
blank page on that. Logic released before the server answered, by that window
or by a round whose dials all failed, and Logic refused at the idle deadline
are owed a reload: at the next `ready` every open lxapp's Logic cold-restarts
once under the session's mocks.

## Targets, versions and Runners

`dev` picks native targets from what it launches: the device's reported
Android ABI, the host macOS architecture. Explicit ABI/arch overrides belong
to `build` and `package`.

### Version checks

The compatibility checks in `lingxia-control-protocol` are pure; reading a
project from disk is its `project` feature, which only the CLI binaries
enable. Project checks apply the build-target window of
[Runtime compatibility](runtime-compatibility.md#build-and-launch-decisions).
SDK pins (Cargo `lingxia*`, the Android Gradle fallback, a Windows SDK tag)
agree and sit in the window, each path-bundle lxapp's `minRuntime` sits in it
and not above the host line, and its installed `@lingxia/*` packages are on
that line. A live peer (the protocol in the runtime `hello`) must speak a dev
protocol between the minimum and current dev-session protocol versions. Commits
are printed by `doctor` and are not a gate.

Every Runner install writes `runner-build.json` beside the app:
`{version, commit, protocol}` from the local Runner install script, or
`{version, release: true, protocol}` when the CLI unpacks a release asset.
The CLI runs a Runner of its own version whose protocol is in range. A checkout
CLI unpacking a release asset records no `protocol`; it is read as the constant
committed at the `lingxia-cli-v<version>` tag (`git show` of the object, not
the working tree). Out of range, a release CLI
re-downloads and a checkout CLI must rebuild
(via the local Runner install script). A Runner without the stamp is refused,
never run: a checkout CLI names the install script.
A checkout CLI running a Runner not built from its commit prints a one-line
note once per CLI/Runner pair (`.foreign-build-noted` beside the Runner).

The project, Runner and `lxdev` session pre-checks have no override: a check
that misreads a project is fixed in the check.
`doctor --project` shows the same verdict for a standalone lxapp.

### Runner installs

Runners install under `$LINGXIA_HOME/runner/<version>`. Installing a release
removes only release downloads older than the newest two that no process runs
from; local builds and suffixed names are never touched. A CI job or scripted
test must set its own `LINGXIA_HOME` (and `LINGXIA_RUNNER_INSTANCE`), or it
installs into the user's Runners.

## Windows Showcase CI

With `CI=true`, `LINGXIA_CI_WINDOWS_STAGE=build` prepares the Windows dev host
and embedded assets without a session address and exits before launch. CI shares
only the executable and adjacent `assets/` within that workflow run.
Each `reuse` launch writes its own dev URLs, copies the path bundles from assets
to its own session, and publishes fresh manifests before launch. Never share a
live session directory or a paired host. Ordinary dev launches still build.

## Platform notes

- Windows over SSH: `lingxia dev` starts the host or Runner through a
  temporary interactive-token task so its window opens on the signed-in
  desktop; without a signed-in session of the same account, startup fails
  with an actionable error.
- `dev -p harmony` from a fresh shell needs `OHOS_NDK_HOME`
  (command-line-tools `sdk/default/openharmony`), its `toolchains` and
  command-line-tools `bin` on `PATH`, and a Java runtime on `PATH` (DevEco's
  `jbr/Contents/Home/bin`), or hvigor's PackageHap fails with "Unable to
  locate a Java Runtime".
- `lxdev app info` carries `logic_features`: a read-only snapshot keyed by
  Logic context id. Desktop/handheld preset changes recreate Logic contexts;
  rotation and resizing keep the feature set.
- Windows `desktop` input uses foreground-only `SendInput`; `--pid` needs
  exactly one visible window. Window screenshots are occlusion-independent,
  but separate native popups may need their own capture. Owner-drawn Win32
  controls may expose no accessibility nodes.
