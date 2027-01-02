# LxApp Container Core and Native Components

> **Audience**: framework developers and maintainers working on `lingxia-lxapp` core container
> mechanics (outside [`bridge-protocol.md`](bridge-protocol.md),
> [`webview-lifecycle.md`](webview-lifecycle.md), [`storage.md`](storage.md),
> [`update-pipeline.md`](update-pipeline.md), [`i18n.md`](i18n.md), and
> [`surfaces.md`](surfaces.md)) or the WebView native-component channel.

## 1. Mental Model

An lxapp is a signed, self-contained package (`tar.zst` archive + `lxapp.json` manifest) loaded
into an lxapp container managed by the process-wide lxapp registry. The container owns three
things: safe extraction and startup, page instance ownership and navigation serialization, and
outbound network/component boundaries.

```mermaid
flowchart LR
  Pkg[".lxapp archive\n(tar.zst + manifest)"] --> Verify["Validate & Extract\n(non-destructive)"]
  Verify --> Registry["LxApps Registry\n(per-app session & authority)"]
  Registry --> Pages["Page Ownership\n(instances + path pins + stack)"]
  Registry --> Nav["Navigation Queue\n(FIFO stack serialization)"]
  Registry --> Guard["Network & Component\nBoundaries"]
```

---

## 2. Archive Extraction and Manifest Validation

### Archive hygiene
- `.lxapp` packages are `tar.zst` archives.
- **Full-file read before decode**: extraction reads the archive into memory before decoding rather
  than streaming from an OS `File` handle, avoiding HarmonyOS cache-handle failures during
  streaming `zstd+tar` walks.
- **32-bit window cap**: the zstd window log is capped at `30` on 32-bit targets (`31` on
  64-bit) so decoder setup does not fail on 32-bit devices.
- **Non-destructive pre-validation**: magic bytes and decoder initialization are validated *before*
  clearing the destination directory so a corrupt download preserves the existing install.
  Permission and xattr preservation are disabled during unpack.

### Manifest rules (`lxapp.json`)
- Every level refuses unknown keys, the top level included: a typo or a stale key fails the
  load with the key's name. The CLI checks the source the same way; it accepts the authoring keys
  `$schema`, `entry` and `framework` and leaves them out of the built manifest.
- Network and privilege permissions live in the registry record, not the manifest.
- `renderer` (`webview` or `gpu`) is manifest-wide and written by the build.
- Apply [Runtime compatibility](runtime-compatibility.md) before executing any package, including an installed or bundled one.
- Page paths and logic entry paths must be relative with normal segments only, no backslashes, and
  no `WebTag` child markers (`~child~`); plugin names and versions must be single safe path
  components.

---

## 3. Startup, Bootstrap, and Registry Invariants

- **Private bootstrap edge**: runtime bootstrap is exported only through a private internal link
  boundary so downstream extensions cannot call bootstrap directly or mint host authority tokens.
- **Home app refresh order.** Serve dev paths directly. Otherwise check the installed
  Home's Runtime target before comparing versions. A retired target yields to the
  bundled Home even at an equal or lower app version. Stage and validate the bundle
  before replacing the install, then recheck pending updates. A dev session or changed
  dev bundle also forces a refresh. Preserve [trial recovery](update-pipeline.md#release-activation-and-recovery)
  when execution may have begun.
- **Bundled plugins**: a `type: lxplugin` bundle ships at `lxplugin/<lxPluginId>/` in host
  assets. [Pinned releases](update-pipeline.md#release-activation-and-recovery) use their own verified set.
  For unpinned sessions, a bundled copy satisfying the declared range replaces any
  installed or pending version older than it (copied to disk, recorded as release); newer versions
  still apply only at the next session start. Update staging skips server versions older than it.
- **Typed launch parameters**: string params stay as plain query pairs; non-string JSON values pack
  into reserved `__lxparams` (bounded to 8 KiB; user code cannot use that key). Launch URLs are
  exposed only for `AppLink` launches and cleared after Logic reads them.
- **Registry concurrency invariants**:
  - Per-app transition locks serialize session replacement so the native-assigned session class
    cannot be lost between remove and reinsert.
  - Never look up an `appid` in the active-apps map while holding an iteration guard on it
    (collect references first to avoid deadlock).
  - Removed instances stay tracked until Logic acknowledges termination.
  - `Main` vs `Aside` open region is claimed atomically under the presentation lock and released
    only on close, not hide.

---

## 4. Page Ownership, Navigation Queue, and Stack Rules

- **Single page owner**: one instance map owns every live `PageInstance`; path pins map route
  path → instance id only for path-pinned singletons (tab pages and headless services); the page
  stack stores **instance ids**, never paths.
- **Path lookup precedence**: topmost matching stack entry → path-pinned singleton → most recently
  active non-isolated off-stack instance. **Surface-isolated instances never resolve by bare path**;
  address them only by instance id or `WebTag`.
- **Tab warm-up**: once the front page has drawn, or its document has loaded (3 s at most), the
  other strip tabs' pages are made one at a time. GPU pages of an app share one View worker, so
  opening them together holds up the front page's frames. Until its turn a tab has no instance;
  selecting it makes one. Finding no page, listing and pinning a new one is one step under the state
  lock, so a warm-up and a navigation never both make a tab's page, and a warm-up never touches one
  that exists. A close, a reLaunch, a cold restart or a later open ends it.
- **Stack uniqueness & LRU protection**: navigation never shares one `PageInstance` across two
  stack entries (the same non-tab route can stack multiple times). Pages on the stack, path-pinned,
  or in isolated surfaces are never evicted by LRU.
- **Navigation queue**: serializes `lx.nav` stack operations FIFO per lxapp (max 8 waiting). Only a
  request identical to the last *waiting* one coalesces with it; running operations are
  never joined. Dropping a ticket before its turn marks it abandoned so the queue never deadlocks.
- **Stack preflight**: forward navigation onto an already-open pinned tab or a full stack
  (10 pages) fails before mutating query/opener state; `redirectTo` cannot target a
  tab page; public View navigation routes require configured page names and reject raw paths.
- **Native-opened plugin pages**: a provider opens a page of a declared plugin with
  `lingxia::plugin_page::open`, as a `Cover` (the host's whole window, sidebar and title bar included, not
  user-dismissable), a `Sheet`, or a `Drawer` (a panel of fixed width at the left edge of the whole
  window, the rest of it dimmed; a press beside the panel or Escape closes it; for desktop windows).
  The dimmed ground comes at once, the panel with its page's first frame, or after 1 s with a
  small system spinner that goes when the page has drawn. A float
  opened over either is laid out over the window too. On a phone, Back in one of the three is a
  `BackPress` with its surface id: a back handler of the page takes it, else a `Sheet` or `Drawer`
  closes and a `Cover` answers `BackgroundHost`. The flow ends with the opener's future or
  `PluginPage`, and a page mounted after that closes at once. Nothing under them is reached by pointer,
  keyboard or a screen reader: the host window (macOS `LxAppWindow.cover`, Windows
  `window_host/cover.rs`) hands the keyboard on. Its buttons, edges, minimizing and maximizing stay
  the host's. A launch waits for a `Cover`, never for a `Drawer`. The
  page runs in its owner's Logic as an isolated instance, without taking the owner's
  `lx.plugin.open` slot. Home owns it by default. A dev host may register one windowless
  owner before creating any lxapp. The first home manifest decides whether home declares
  that plugin and keeps ownership for the run. Otherwise the registered owner uses an
  in-memory declaration and empty App, with the ordinary plugin installer.
  An open waits for the first lxapp on screen. A closed owner's Logic starts with no page
  and the page opens once `App.onLaunch` settles. The Logic stays leased and exempt from
  preemption through the native flow. An idle windowless owner can give up its worker again.
  A partial drain keeps the registered host's page owner. An empty keep set ends them all.
  One native flow per plugin id; `lx.plugin.close(result)` ends the plugin's front flow as it is called:
  this one, once mounted, unless its `lx.plugin.open` flow is newer and has a surface of its own
  (Logic cannot tell which page calls). Its surface closing by any path cancels it. The newest mounted flow's page
  is in front of every lxapp, so dev page commands without a page target it; a test run ends
  every flow before each spec.
- **Floats of an lxapp**: the plan keeps every open float and says with `visible` whether it shows
  (`SurfaceManager::place_floats`); one the plan drops is closed. A hidden float keeps its page and
  what is typed there. The ground a float lies on is a view of the float's own window on macOS and a
  window right under it on Windows (`window_host/ground.rs`), which also disables the page windows
  under a modal float. `on_low_memory` unloads the pages of hidden surfaces; no desktop calls it, and
  one that did would close hidden floats.

- **Logic without a page**: a host addon's `LogicLauncher` (private link symbol, handed only to
  registered addons) ensures the session, starts its worker and `App.onLaunch` under the
  admission permit and transition lock, then waits for onLaunch outside both. It refuses home,
  the reserved plugin owner and control-class sessions. A session whose Logic already runs just gets a lease; one that is
  open or was shown without live Logic is refused `E_INVALID_STATE`. On any later failure
  (onLaunch timeout, a context that failed in its worker) the launch ends the session it
  started and waits for its worker before returning.
- **Launcher-started**: a session the launcher started that the host has not shown since
  (`windowless_start`; on first present the pending destroy is cancelled before the mark is
  cleared). Every rule below except leases applies to these alone; home, control surfaces, warm
  closed apps and the browser tab owner behave as without the launcher. They share a cap of one
  worker less than the pool.
- **Preemption**: a user open that needs a worker and finds none free ends launcher-started
  sessions (unleased first, then oldest start; leased ones go last, they are not exempt) before
  it takes its admission permit or presentation lock, and only when the open's own refusal checks
  pass. Never the opening app, its caller or an owner opening or serving a native plugin page. The opener's thread waits
  up to 2 s in all for a worker to come back. Each victim is re-checked under its transition and
  presentation locks and retired with no hide. With no such session the open fails `E_QUOTA` as
  before.
- **Leases**: a `LogicLease` binds one context and keeps it from the idle timer, and puts it
  last for preemption; restart, channel switch, quarantine and low memory still end it (once
  shown, the low-memory LRU evicts a leased app like any other). A timer due while leased is
  deferred to the last lease's drop (a present clears the deferral). A launcher-started session
  gets a 60 s destroy when its last lease drops, or when an open fails after that drop; that
  timer ends it through the same locked re-check.
- **Low memory** additionally ends one unleased launcher-started session, then evicts exactly as
  before; a leased launcher-started session goes only when neither found anything.
- **Open after a windowless launch** sends no second onLaunch; what it asks goes to `onOpen`,
  whose answer the first page waits for, and the start page `onLaunch` picked is used then.

---

## 5. Native Authority and Network Access Guards

- `NativeControlPlaneAuthority` has no public constructor, `Clone`, serde, or global getter; it
  validates against the active platform instance by identity (see
  [`trusted-control-plane.md`](trusted-control-plane.md)).
- **Network security**:
  - Empty `trusted_domains` means **deny all**. Wildcards (`*.example.com`) match subdomains only;
    single-label wildcards (such as `*.localhost`) are rejected. `*` allows every public host.
  - Every request and redirect is checked against session cancellation, domain allowlist, and a
    DNS-rebinding guard that rejects if *any* resolved IP is non-public (loopback, RFC1918,
    link-local, ULA, multicast, or IPv4-mapped private IPv6).
  - Plain `http://` and `ws://` are refused outside a dev session, for every request an lxapp
    makes (Logic `fetch`, View `fetch`, images, media, downloads): the host caches some of what
    it fetches, so a network on the way must not be able to rewrite it. Host-owned fetches
    (registry icons, favicons, update packages) are outside this policy.
  - A GPU page's `fetch` of an http(s) URL is judged by the policy (scheme, grant, session)
    before the HTTP store is consulted, then passes the dev build's `ViewFetchHook` (test
    routes, scenarios, mocks, capture) before the store, so nothing those answer is stored.
    The shell frames the answer for the View host with its status and type
    (`lingxia_view::platform::FETCH_TRAILER`); a `HEAD` is `fetch-head:` and never touches
    the store.
  - **Dev-session relaxation**: private IPs are allowed in dev sessions **only** when the request
    host is a literal IP address (and still permitted by `trusted_domains`). A domain resolving to
    a LAN IP is still rejected even in dev mode.

---

## 6. Native Components (WebView overlay channel)

WebView native-component traffic (`mount`, `update`, `unmount`, `ready`, `page.scroll`) uses two
transport architectures depending on platform capabilities:

- **Apple / Android / HarmonyOS (direct platform channels)**: the page bridge (`@lingxia/webview/bridge`) posts straight to
  platform-native channels, bypassing `lingxia-lxapp`. Platform component managers own lifecycle
  and visibility directly.
- **Windows (in-process Rust component host)**: WebView2 has no separate
  native-component channel, so an injected shim wraps component messages over standard
  `window.chrome.webview.postMessage`, enables throttled scroll/resize tracking, and disables
  compositor overscroll (`overscroll-behavior: none`) so Win32 overlays do not tear away from DOM
  rects. `lingxia-lxapp` intercepts the envelope and dispatches to the in-process
  component host registered by `lingxia-windows-sdk`, also forwarding page visibility and
  destruction.
- **Handshake & platform quirks**: host events buffer per component until the View registers its
  handler and sends `component.ready`. On Windows, Win32 mutations marshal to the window thread
  without holding state locks across re-entrant Win32 calls.
