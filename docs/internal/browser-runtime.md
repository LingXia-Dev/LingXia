# Browser Runtime, Browser Shell, and Local Proxy

> **Audience**: framework developers and maintainers working on `lingxia-browser`,
> `lingxia-browser-shell`, `lingxia-proxy`, or `lingxia::embedded_browser`. WebView creation and
> teardown live in [`webview-lifecycle.md`](webview-lifecycle.md).

## 1. Mental Model

LingXia's embedded browser splits cleanly into three layers: `lingxia-browser` owns navigation
policy, tab state, and download ownership; `lingxia-browser-shell` owns user-facing persistence
(history, privacy, address bar and its action slot) and bundled GPU View system pages; and `lingxia-proxy`
provides an optional local CONNECT/MITM proxy coordinated fail-closed with WebViews and downloads.

```mermaid
flowchart LR
  Shell["lingxia-browser-shell\n(history / address bar / GPU system pages)"] --> Core["lingxia-browser\n(navigation policy / tabs / downloads)"]
  Core --> WV["Managed WebViews\n(BrowserTab profile, no bridge)"]
  Proxy["lingxia-proxy\n(127.0.0.1 CONNECT / rule-list / MITM)"] -.->|"Fail-closed proxy\n+ sequence-ordered download sync"| WV
  Proxy -.-> Core
```

---

## 2. `lingxia-browser`: Core Runtime

- **Identity & authority**: the built-in browser owns app id `app.lingxia.browser` and receives a
  single-install `NativeControlPlaneAuthority` at bootstrap so it can host its own `ControlSurface`
  system pages.
- **Navigation policy**:
  - `http`, `https`, `lx` (main frame only), `file`, `about:blank`, and `about:srcdoc` stay
    in-WebView; `about`, `data`, `blob`, and `javascript` are never handed to external apps.
  - External schemes require **both** main-frame navigation and user gesture. A short-lived
    transient user-activation window (10 s) carries activation across `http(s)` redirects (such as
    OAuth → custom scheme) and is consumed on first external launch.
  - Target URL normalization upgrades `http://` to `https://` except for loopback (and, in dev
    sessions only, private LAN IPs).
- **Tab state and lock invariants**:
  - Each tab UUID maps 1:1 to a managed WebView under `app.lingxia.browser` with a monotonic
    creation token to discard stale async callbacks and pending-URL coalescing during creation.
  - Existing tabs cannot silently flip ephemeral/persistent `data_mode` or `standalone` status
    (explicit promote/demote is disallowed for ephemeral tabs and those of a callback window). A
    tab that shows a callback window has no navigation policy of its own: the surface answers.
  - **Lock invariant**: never emit tab-changed or tab-closed notifications while holding the
    browser state mutex — listeners synchronously read tabs or re-enter close.
  - **No bridge on tab documents**: browser tabs never install the LingXia bridge. History
    recording skips ephemeral, standalone, callback-window, and load-error documents (tracked via
    explicit error-page flags rather than URL matching).
  - **A crashed page** gives way to the error document, whose Retry is the person's; nothing loads it
    again by itself, or a page that crashes on load would do so in a loop. Android's view is dead
    then, so the tab gets a new one under a new creation token; a surface that holds the tab puts
    it in the old one's place. An error document that crashed before it was drawn is not tried again.
  - **The error document** stands for an address that failed. The tab keeps that address
    (`tab_failed_url`): a shell shows it, and Reload loads it. Back goes through `go_back_in_browser`,
    from the button as from `lxdev browser back`. ArkWeb and WebView2 give the failed address and the
    error document a history entry each, so Back passes both, or it would fail again and end where it
    began. The view keeps the addresses that failed; without one Back is the engine's own call. WebKit gives neither one, so Back there goes to the current entry, not to the one before.
- **Page script**: snapshots, refs, actionability and synthesized input run in the document as
  `lingxia_webview::page_script`, shared with lxapp page WebViews (`lxdev page snapshot`). Refs
  are numbered past every earlier document of the same tab (or page instance), so a ref never names
  an element of a later document; a change to the script's ops changes both hosts.
- **Downloads**: owned by `lingxia-transfer` as browser-owned downloads. A file is asked for once
  more, with the cookies the tab's own store has for its address, without the `SameSite=Strict` ones
  when the page it is asked from may be another site's; a redirect to another origin
  drops them, no event carries them, and an ephemeral tab's are not kept for a retry. Any change to the
  browser download network policy pauses all active browser downloads under the same lock that
  guards task network capture so downloads cannot leak over direct connections.

---

## 3. `lingxia-browser-shell`: Product Shell and System Pages

- **State persistence**: history (SQLite WAL, `http`/`https` only), privacy controls
  (`control-surface-only`, backed by WebView data stores), proxy settings (macOS/Windows), and
  cached site icons all live under the host's app-state directory. Sidebar pin identity, site pin
  metadata (`{ id, url, title }`), and mixed ordering belong to `lingxia-shell`.
- **Address-bar classification**: `file://` passes through; recognizable hosts/IPs infer `https`;
  bare non-host strings or inputs with whitespace classify as search queries; malformed schemes are
  rejected as invalid.
- **System pages**: bookmarks, history, downloads, and settings are bundled as a GPU View lxapp
  (`app.lingxia.browser`) whose Logic calls `lingxia-browser-shell`'s native routes, and opened as `ControlSurface` pages through the facade.
- **The web UI owns search, bookmarks, and the start page**: engines, the default, bookmarks
  (groups, ordering, Netscape HTML import/export), the start-page background, and their storage
  live in the lxapp. The shell has no engine list, no template, and no bookmark store.
- **Start page**: a blank main tab shows an isolated instance of the web UI's entry page (GPU only;
  a WebView entry logs once and leaves the tab blank). Its title is the page's navigation-bar title,
  its icon the app's icon.
- **Words in a native address bar**: `resolve_input` answers `search` after making an unpresented
  entry-page instance with query `{ search, tabId }`; its `tabs.open` for that tab disposes it.
  No web UI refuses with `search_fallback_unavailable`. No open within 3 s ends the handover with a
  log: the instance is disposed and the words stay in the field.
- **Web UI routes** (control-surface-only, app `app.lingxia.browser`): `tabs.watchActive`
  (`{ tabId, atStart, dataMode, url?, title?, focusToken? }`), `tabs.claimFocus`,
  `tabs.open({ url, tabId? })` (http/https; a `tabId` must be the active main tab, else
  `staleTarget`) and `addressBar.resolve` (`{ kind: 'address', url } | { kind: 'words' }`); plus
  `history.list` and `shell.{pins,watchPins,pinSite,updateSitePin,unpin,reorderPins}`.
- **Address-bar actions**: `addressBar.setActions({ tabId, url, actions })` puts up to 3
  `{ id, icon, selectedIcon?, label, selected?, key? }` on the active main tab (else `staleTarget`);
  `addressBar.watchActionPresses()` streams `{ tabId, id, url, title }`. The icon SVG is copied
  into the host cache and drawn as a tinted 16 pt template. Desktop chrome shows each action as a
  capsule button, a page-menu item and Cmd/Ctrl+`key`; a press is only reported, and the web UI
  answers with `setActions`. A set for an address the tab has left is dropped; a later address
  draws the buttons unselected. Nothing shows on a start or non-web page, or once the web UI
  session that set them ends. The bookmark button is this slot, run by the entry page's kept
  instance, which desktop chrome makes whenever it presents a browser main.
- **Bookmarks keep their pin by id**: a pinned bookmark stores the `pinSite` item id and follows
  `watchPins` by that id; a site pin store of another version is not read (the sidebar starts
  empty and logs once).

---

## 4. `lingxia-proxy` and Fail-Closed WebView Coordination

### Local CONNECT proxy
- Binds `127.0.0.1:0` for both `CONNECT` tunnels and plain HTTP forwarding; routing policy
  (`Direct`, `Socks5`, `Block`, rule-list, or auto-switch) swaps atomically for new connections.
- Rule-list updates bootstrap directly through the configured upstream SOCKS5 over HTTPS only.
- **MITM capture** (opt-in `capture` feature):
  - Signs per-domain leaf certificates on the fly from a caller-supplied root CA; `lingxia-proxy`
    never auto-installs certificates into OS trust stores.
  - Upstream TLS always validates against OS native roots (fails if none are available).
  - **Zero-overhead gating**: MITM runs **only** when a capture subscriber is attached and a CA is
    configured (and plain HTTP capture only when a subscriber is attached); otherwise connections
    stay opaque bidirectional tunnels.

### WebView and download coordination (`lingxia::embedded_browser`)
- **Fail-closed**: `require_local_proxy(port)` installs `127.0.0.1:port` without direct failover
  (if the local listener dies, traffic fails closed). Unsupported platforms return an error and
  the caller must not open the page.
- **Platform scope**: Apple scopes to browser data stores (lxapp pages remain unproxied); Android
  and HarmonyOS are app-wide.
- **Threading gotchas**: fails immediately if called on the Android main thread (Chromium acks on
  the main looper); Apple blocks the caller until the main thread applies (never call while the
  main thread waits on the caller).
- **Sequence-ordered download sync**: a monotonic apply sequence ensures a slow WebView proxy
  apply cannot overwrite a newer download routing decision. `block_downloads()` pauses active
  downloads without removing the fail-closed WebView proxy; `reapply_local_proxy()` rewrites the
  existing proxy in place after suspension; `use_system_network()` clears both WebView and download
  proxy routing.
- Browser download history exposed to control pages is capped and stripped of URLs, credentials,
  headers, and filesystem paths.
