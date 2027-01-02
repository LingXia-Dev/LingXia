# WebView Lifecycle (Cross-Platform)

> **Audience**: framework developers and maintainers working on WebView creation, security profiles,
> page ownership, presentation, memory reclamation, or teardown across platforms. See
> [`trusted-control-plane.md`](trusted-control-plane.md#ingress-lock-discipline) for ingress lock
> discipline, [surfaces](surfaces.md) and [adaptive layout](adaptive-layout.md) for presentation and host chrome, and
> [`docs/skill/lxapp/lifecycle.md`](../skill/lxapp/lifecycle.md) for the author-facing hook contract.

## 1. Mental Model

Five ideas govern WebView creation, presentation, and teardown across every platform:

1. **The `lingxia-webview` core is deliberately dumb.** It creates native WebViews, enforces
   security-profile capabilities, normalizes native signals into typed navigation and state events,
   and handles teardown. It knows nothing about hosts, `openURL`, tabs, or
   pages — all navigation, scheme, download, and new-window policy lives in **creator-supplied
   callbacks**. The only scheme the core reserves is `lx-apple` (the Apple bridge transport).
2. **The security profile is the real boundary, not the platform engine.** Four profiles —
   `AppPage`, `BrowserTab`, `Embedded`, and `WebFlow` — determine bridge installation, storage persistence,
   downloads, dialogs, and navigation rules. Reason about a WebView by its profile, never by
   `WKWebView` vs Android `WebView` vs ArkWeb vs `WebView2`.
3. **`PageInstance` is the unit of app lifecycle.** It wraps a page's view (a shared WebView
   handle for WebView pages or a native endpoint for GPU pages) and owns identity, surface coupling,
   and disposal. App-page hooks (`onLoad` / `onShow` / `onReady` / `onHide` / `onUnload`) fire on
   `PageInstance`, never on the raw WebView.
4. **Visibility comes from the SDK container, not the core.** `onShow` and `onHide` are driven by
   the platform UI layer attaching or detaching the view (`Mounted` / `Visible` / `Hidden`), never
   by `lingxia-webview`.
5. **Teardown is multi-edge and comes in distinct flavors.** `PageInstance` and `WebView` form a
   reference cycle broken by **two** edges (detach drops `Page → WebView`; matched destroy clears
   the delegate `WebView → Page`). Native teardown occurs only when the last WebView handle drops. Reset, eviction, discard, disposal, and app termination are
   distinct operations.

```mermaid
flowchart TD
  Req["Requested → NativeCreated → ControllerAttached → Ready"] --> Live["Live PageInstance\n(Mounted → Visible ⇄ Hidden)"]
  Live -->|"Pop / redirectTo / switchTab drop"| Reset["Page Reset (two-phase)\nDeferred park + terminate page Logic;\nrebuild from HTML on next entry"]
  Reset -->|"Next entry"| Live
  Live -->|"Hidden main tab over RAM cap"| Discard["Discard WebView\n(keep PageInstance, page Logic, data)"]
  Discard -->|"Next show / navigate"| Live
  Live -->|"Inactive count > tabbar + 10"| Evict["LRU Eviction\n(no onHide/onUnload, no cascades)"]
  Live -->|"Surface close / Reclaimed / AppClosed"| Dispose["Full Disposal\n(owner + content cascades,\nonHide → onUnload, both cycle edges)"]
  Live -->|"Terminate / shutdown"| Shutdown["App Shutdown\n(cancel resets, close surfaces,\ndetach + matched destroy, drain Logic)"]
```

| Layer | Responsibility |
| --- | --- |
| `lingxia-webview` | Generic core: profiles, registry, single-flight creation, event normalizer, platform backends |
| `lingxia-lxapp` | `PageInstance` lifecycle, page maps, surfaces, reset/eviction/discard, shutdown |
| `lingxia-browser` | Browser tabs: tab state and delegate, navigation/download/new-window routing, tab discard ([`browser-runtime.md`](browser-runtime.md)) |
| Platform SDKs | UI containers that attach views, report visibility, and host surfaces ([`surfaces.md`](surfaces.md)) |

---

## 2. Security Profiles and WebView Kinds

Profile capabilities live in one Rust rules table. Backends read its fields and never branch on
profile names; Android and Harmony receive the rules inside the create-options
token and reject incomplete tokens so no platform keeps a stale copy.

| Rule | `AppPage` | `BrowserTab` | `Embedded` | `WebFlow` |
| --- | --- | --- | --- | --- |
| LxApp bridge transport | Installed | **None** | **None** | **None** |
| One-way `window.lingxia.postMessage` | No | No | **Yes** (main frame, `<= 64 KiB` JSON) | No |
| Native-component bridge & baseline CSS | Yes | No | No | No |
| `lx://` scheme | Served by default | Creator-registered only (none) | Creator-registered only | None |
| Navigation handler | Optional (`lingxia-lxapp`: allow `lx`/`data`/`blob`, cancel `about:`, forward the rest to the system URL opener) | Optional (web URLs stay in-WebView; other apps' links forwarded after a tap, except the schemes of `web_navigation.rs` no web content may open) | **Required** (creation fails without it; creator judges every top-level load) | **Required**, as `Embedded` |
| New window | Creator handler, else dropped | Creator handler (opens managed tab) | Creator handler (default: judge & load in place) | Creator handler (default: load in place) |
| New window a script opens by itself | As above | As above; none in an ephemeral tab | As above | None: only right after a tap or key |
| Downloads | Rejected at build time | Handed to creator's download flow | Cancelled; the creator's blocked-download callback gets the URL only | Cancelled; as `Embedded` |
| JS `alert`/`confirm`/`prompt` | Answered without UI | Shown; after a fourth quick one none until the person reloads or enters an address | Answered without UI | Shown; after a fourth quick one none again |
| JS dialogs on Windows | As above | WebView2 draws its own: it names the site and goes with the view, but a fourth quick dialog and `beforeunload` still show | As above | As `BrowserTab`; stays open from the flow's end until its view goes |
| An element fills the screen | No | Apple: yes, but not in an ephemeral tab | Fills its box; the creator hears it | No |
| A server's user name and password, Apple | As its dialogs | Asked, named by the server; says when it is not the page's, or plain http; kept for the session | As its dialogs: the server's refusal shows | As `BrowserTab` |
| "Leave this page?" (`beforeunload`) | Not asked | Asked on Windows only: Cancel would keep a page from ever being left, and WebKit has no public hook to ask | Not asked | As `BrowserTab` |
| Camera, microphone, location, file chooser | Camera and microphone refused: a page captures through `lx`, where its lxapp's grants hold. The rest not refused by the profile | Not refused by the profile; Android and Harmony ask the person first, by origin and question (`site_answer`). An ephemeral tab refuses camera and microphone, location as a `WebFlow`, and files where the engine asks | Camera and microphone as its policy allows the origin; the microphone also needs the lxapp's `microphone` grant. The rest not refused by the profile | Refused; WebKit does not ask the host for a location, and WebView2, and WebKit on iOS before 18.4, not for files |
| Website data / DOM storage | Non-persistent; DOM storage off | Persistent, shared across tabs; DOM storage on | Non-persistent (ephemeral); DOM storage on | As `Embedded`; starts empty even in a shared store |
| Proxy | Not applied | Applied (or creation fails) | Applied (or creation fails) | Applied (or creation fails) |
| Document binding (Android/Harmony) | Bound on commit/finish | Proven visible commit only; no Android port | No port exists | No port exists |
| Pinch zoom, a page over the whole window (Android) | Neither | Both except in ephemeral tabs | A `<webview>` fills the window by its owner | Neither |

Native logs keep only the scheme and host of a web address, and only the scheme for `file:`,
`data:` and `blob:`. An lxapp's own page paths stay intact. For `lx://` and `lingxia://` files,
omit only the query and fragment.

Ephemeral means a store of the view's own, except where the engine has none. HarmonyOS keeps one
incognito store for the whole app. `WebFlowData.ets` clears it before the first load of a `WebFlow`
or ephemeral `BrowserTab`, and again when the last such session ends and its view is gone. ArkWeb clears no service worker and no Cache Storage, so no view
of that store has either, a page's `<webview>` included: a script takes both away before the site's own run, in every
frame. A dedicated worker still reaches the caches. A view that is only hidden keeps its session. Android
WebView before 119 has no profiles and uses the app's global store, which nobody clears: the app's
other web pages live in it.

`persistent_data: false` holds for an `AppPage` on Apple and Windows only. On Android and HarmonyOS
its cookies and HTTP cache are in the default store with those of the browser's tabs: the pages of
all lxapps share them, and they stay when a page closes. Clearing the browser's data takes them too
(`data_store::clearing_limits().includes_app_pages`).

For every profile but `AppPage`, the primary security gate is that **no lxapp bridge transport is
installed** on any backend (downstream admission in [`trusted-control-plane.md`](trusted-control-plane.md)
is not enough for untrusted documents).

**WebView kinds**: **LxApp page** (`AppPage`, `PageInstance` delegate, full lifecycle); **Surface
page target** (`AppPage`, isolated `PageInstance` in an overlay/window); **Surface URL target** (a managed
browser tab or a platform WebView that asks `lxapp::url_surface_loads` about navigation and
`url_surface_dialog_title` about dialogs);
**Browser tab** (`BrowserTab`, browser tab delegate, no app-page lifecycle; load failures render host HTML at
`about:blank` tracked by delegate state so a user's `about:blank` is unaffected); and **Embedded
`<webview>`** (`Embedded`, child tag with reserved `~child~` segment and no page instance id,
admitting trusted `https://` hosts or single-file `lx://` and torn down with its owning page).
Its `window.lingxia.postMessage` is attributed by the platform's frame metadata; an Android WebView without message
listeners has none, so `KeyedMailbox` tells each main-frame document a key of its origin and takes messages by it.
`web_flow::embed` returns a `WebFlow` bound to a host or plugin GPU View page visit.
`source()` supplies the single-use `lx-web-flow:` source for that page's `<webview>` (`WebFlow` profile).
Only native code receives the callback URL through `wait()`.

**What an embedded box shows** has one account in Rust (`page/screen.rs`), fed by the events below; the adapters only
show or hide the view by it, and the View's `useWebView()` hears its snapshots in order. A failed or ended document is
hidden, never replaced by a page of ours, and its still picture is dropped with it. What a failed later load leaves:

| | The document before | `goBack()` after the failure | `reload()` after the failure |
| --- | --- | --- | --- |
| WebKit | stays loaded behind the empty box | shows it again as it was | loads the failed address |
| Chromium, ArkWeb | left for the engine's error entry in the history | one engine step back: its form fields come from the engine's history, script state does not unless the page was kept in its back/forward cache | the engine's own reload of the failed entry |

The engine's own address is no proof of what is on screen. WebKit names a load's address right after the policy let it
go, before it starts, and takes it back if the load fails or is overtaken; Windows, Android and ArkWeb name it after the
start. A step inside the page is an address with no load; `pushState` does not even ask the policy. After `goBack()`
WebKit names the address first, so whether that was a load or a step is known only when it starts one or stops loading.

`reload()` never sends a form. Every top-level request the policy judges says whether it carries one (`sends_form`), a
redirect anew, and the mark goes with the load to its page. A form that failed is gone back to; a page that answered
one is loaded by its address, also after a step back to it, which no engine asks about. Android and ArkWeb would ask
the app before they send a form again; they are told no, and that ends the load, which they report nowhere else. WebView2 names the form's `Content-Type` for
the whole navigation, also after a 302 has dropped the form: such a page counts as an answer on Windows, and if it
fails, `reload()` goes back to the form. WebKit's own reload (its menu, the browser's button)
would send the form again without a word; the policy loads the address instead, in every profile. A step back that finds
no cached page asks the person first; where dialogs are not shown, it is refused and the page stays.

**A refused navigation sends no request.** On WebKit and in Android's `shouldOverrideUrlLoading` the policy is asked
before anything is sent. WebView2 fetches the page meanwhile and does not take that request back, so every document
request passes the host (`windows/requests.rs`): the latest word on its address answers it, 204 for a refused one, and
one that no word comes for goes on after 100 ms. That filter must be there before the view's first page; added later it
stops nothing. It lies only on views with a data folder of their own: a browser tab refuses no web address. In the same
views, but for an lxapp's pages, a site's service worker does not answer for its pages
(`Network.setBypassServiceWorker`), since WebView2 names nobody the requests it makes ahead for one; a frame of another
site that has a service worker of its own stays out of reach. Android asks `shouldOverrideUrlLoading` about no form, and
about a frame only for a scheme that is not the web's; `shouldInterceptRequest` sees both, but no redirect, and of a
frame only web addresses are looked at there. So inside a frame nobody notices a redirect to a web address, nor a form
sent to an app's own scheme. A redirect to such a scheme is checked. Web flows use
`UnaskedNavigations` and `judges_frames` to intercept callbacks in frames and forms.

`failed` means that `reload()` is worth calling, but for a download. After a crash the native view is unusable on Android, so every
platform opens a new one at the address the document was at. A web flow ends on a crash or if
view creation fails, leaving the box `closed`. A new `src` on the same handle starts a new history.

---

## 3. Creation Pipeline and Platform Semantics

### Identity, single-flight, and reuse

Every WebView is keyed in the global registry by `WebTag` (`appid:path[#session]`), isolating
sessions. Core creation advances through `Requested → NativeCreated → ControllerAttached → Ready →
Destroyed`. Creation is strictly idempotent per `WebTag`:
- **No existing instance**: delegate to platform backend creation.
- **Exists, different effective options** (profile, registered schemes, or handler presence):
  **fail** — never silently reuse an incompatible view.
- **Exists, same options, carries any callbacks**: **fail** — callbacks are immutable after first create.
- **Exists, same options, no callbacks**: reuse the existing WebView.

Above core readiness, `lingxia-lxapp` wires the `PageInstance`, creates the page's Logic service,
loads the page HTML, and marks the WebView ready. Browser tabs do not wait on page readiness; they
discard stale async creates by tab creation token ([`browser-runtime.md`](browser-runtime.md)).

### Event normalization and ingress locking

All backends submit raw native signals to a per-WebView event normalizer that delivers correlated
navigation IDs, exactly-once terminals (`Started` → `Succeeded` / `Failed` / `Cancelled`),
coalesced state changes, and flattened FIFO order. Because the normalizer's registry lock is
process-wide and **not reentrant**, ingress checks must obey
[`trusted-control-plane.md`](trusted-control-plane.md#ingress-lock-discipline).

### Platform creation and ready differences

- **Apple (iOS/macOS `WKWebView`)**: dispatches synchronously to the main thread, configures
  `WKWebViewConfiguration` (the `lx-apple` scheme and bridge message handler only for `AppPage`; a
  lifecycle handler for bfcache binding reset), registers the WebView, and reports ready
  immediately. Presentation resolves the webtag to its page instance once; containers reparent and
  report the page shown.
  WebKit starts a web process on the main thread at a view's first load. So the documents of
  `<webview>`s start one at a time in the whole app, the next after a turn of the main thread, in
  the top layer first and off screen last (`gpu_page/webviews.rs`); a document opened another way
  passes this line by. Browser tabs and WebView pages do not wait in it.
  A site gets no location on macOS: WebKit asks its host only through a private hook there. On iOS
  WebKit asks the person itself.
  While an element fills the screen, WebKit keeps the view in a window of its own and puts it back
  by itself: a container leaves such a view alone (`fillsScreen`), or calls `leaveScreen()` before
  it takes it elsewhere.
  All Apple builds use **public APIs only** — no private selectors, KVC, or WebKit swizzling
  (`isInspectable` exposes Web Inspector; an injected script reports file-input `accept` filters
  before macOS opens `NSOpenPanel`).
- **Android (`WebView`)**: Rust requests Java creation and awaits one JNI completion (ready or
  failed, answered exactly once). Each load gets a process-monotonic token; `onPageStarted` and
  `onPageCommitVisible` must match it before minting a document generation. On API 23+, an `AppPage` binds a fresh `MessagePort` pair only after a
  matching top-level commit and revokes it on navigation, reload, renderer loss, or teardown
  (`JavascriptInterface` stays `Unproven`; API 21/22 lacks commit callbacks).
- **HarmonyOS (`ArkWeb`)**: two-phase creation. Rust registers the WebView immediately and sends
  the options token to ArkTS to create a `WebviewController`, but readiness completes only when
  ArkUI emits the controller-attached ack (`Web.onAppear` for pages, `Web.onControllerAttached` for
  browser tabs) — the controller-creation call returning does **not** mean ready. Dropping the last
  handle triggers ArkTS destruction and idempotent Rust cleanup.
- **Windows (`WebView2`)**: `AppPage` uses an injected host object and web messages; `about:blank` host HTML
  (load-error pages) loads via `NavigateToString` because `WebResourceRequested` never sees
  `about:blank`. Only `BrowserProcessExited` and `RenderProcessExited` count as document
  termination; GPU/utility/subframe exits and renderer hangs must not invalidate the main document.

#### Windows: one WebView UI thread

One STA thread, `lingxia-webview-ui`, owns every WebView2 controller and every
WebView host window. The invariant is that **this thread never blocks on
another thread**; other threads may block on it.

- A thread per controller made host layout wait across UI threads. Two such
  threads deadlocked until the 10 s command timeout, because a waiting thread
  does not run its own queued commands (a white page on Back).
- `WebViewInner::create()` runs creation on the UI thread. A caller on
  another thread waits until the WebView is registered, because callers query
  it immediately after.
- Every command goes through the controller's FIFO queue.
  - On the UI thread it runs in place, unless one of the same controller's
    commands is already running further up the stack. Then it runs when that
    command returns.
  - A UI-thread caller that needs an asynchronous reply waits in a nested
    message loop. It is refused (`SameThread`) only for a controller whose own
    command is running up the stack.
- Thread wake-ups go to a message-only dispatcher window, never to thread
  messages: modal loops (menus, sizing, WebView2's creation pump) drop thread
  messages.
- `Shutdown` parks foreign controllers out of the parent, retrying every
  100 ms for up to 10 s, then closes the controller and destroys the parent.
- A same-tag replacement waits up to 2 s for the retiring generation to close.
- Host windows created off the UI thread are created on it through
  `run_on_webview_ui_thread`. `WM_QUIT` on the UI thread is ignored; the app
  exits through the host message loop.

---

## 4. Page Ownership, Surfaces, and Lifecycle Dispatch

- **Ownership**: page ownership and path pins follow
  [`lxapp-container.md`](lxapp-container.md#4-page-ownership-navigation-queue-and-stack-rules). An **isolated surface instance** is never
  path-pinned, so an overlay or window at `/home` never replaces a main or tab page at that route.
  Setup waits for the worker's page-service acknowledgment before loading the View. An opener
  already on that worker creates the service inline and signals the same wait. Disposal and
  session close interrupt it. A view-only page skips it.
- **Page owner and dual surface cascades**: each `PageInstance` records its owner (a page, a
  scene, or the host). Disposal runs two re-entrant-safe cascades: **owner cascade** closes every
  surface this page opened (reason owner-closed, or app-closed on shutdown); **content cascade**
  closes the surface hosting this page and propagates the real reason (e.g. reclaimed) so the
  opener never posts into a dead handle. Surface pages follow **close destroys, hide preserves** (no
  TTL; hidden surface pages are reclaimed only on close or a low-memory signal).
- **Lifecycle clocks and renderer recovery**: `PageInstance` transitions `Created → Mounted →
  Visible ⇄ Hidden → Disposed`, tracking three independent clocks (entry phase, visibility, and
  whether `onReady` has fired). Re-entering a cached instance repeats `onLoad`/`onShow` without repeating
  `onReady`; preloaded tabs stay `Idle` until entered. App hooks run as independent tasks; page
  hooks run serially per page. On renderer termination, Apple reloads the page HTML in place
  (preserving the page's Logic service, Logic `data`, and visibility while replaying `onReady` and clearing dead
  native-component mounts); other platforms run a coalesced session restart back to the initial
  route (never restarting a closed or backgrounded app on a late callback).
- **Dev page reload**: in a debug dev session, a save to a WebView page's View loads that
  page's HTML again in its existing WebView, the same path as Apple renderer recovery minus the
  recovery flag: the instance, its Logic service and `data` stay, bridge-ready state resets, the
  host pushes `data` to the new document and only `onReady` replays (`onLoad` never does). A page
  that is leaving or whose WebView was discarded is skipped and builds the new document on its
  next entry.

### Links to other apps

One act of the person in a document lets one link out to another app (`LeaveGate` in
`web_navigation.rs`), and opening the document counts as the first. An act is a tap, a click or a key,
not a scroll. Acts do not add up; a redirect may use one seconds later; a dropped link uses none. The
document must be on screen, the link top level and the app in front. The log says why a link was dropped.
In a page's box, on screen means that the status is `done`, or that the first load is still on its way: one
that leads straight to another app opens it and leaves the box `failed` (`sourceOpensApp`). A `reload()` of
a failed document opens it again, and so counts as an act. WebKit runs the document before behind the empty
box of a failed load; its links are dropped.

The view that holds the document reports the act before the engine handles it: a managed view through
`WebViewDelegate::on_person_acted`, a plain one through `url_surface_person_acted`.

| Platform | What sees the act |
| --- | --- |
| macOS, iOS | `InputReportingWebView`: mouse and key events; a tap recognizer beside WebKit's own, and `pressesBegan` |
| Android | `PersonActs`, in `onTouchEvent` and `dispatchKeyEvent` |
| HarmonyOS | `PersonActs`, on the `Web` component's touch, mouse and key events |
| Windows | the surface window: mouse, touch and pen; the keys WebView2 reports |

Some acts no view sees. A screen reader, a switch or a voice presses a link by an accessibility action.
WebView2 keeps ordinary keys from its host, Enter and Space among them, and a view without composition its
mouse too. For these the engine's word counts as an act (`by_engine`):

| Engine | Its word | When |
| --- | --- | --- |
| WebView2, Android WebView, ArkWeb | `IsUserInitiated`, `hasGesture()`, `isRequestGesture()` | always |
| WebKit | `linkActivated` | while VoiceOver or Switch Control runs |

It counts only if no act was reported within 5 s, which is how long Chromium lets one act last: until then
the flag stays true for whatever a script does. The price is that a second press no view sees, on a link to
another app within those 5 s, is dropped. A redirect carries the flag of its navigation on and is no new act,
however late. Navigations the host asks for carry it in WebView2 too and never count.

WebKit says `linkActivated` of a script's `a.click()` as well, so with VoiceOver a script can open one app
every 5 s. It says nothing of a button that goes there by script, so that button opens one app only once.

In a web flow, a script can open a new window only after an act (`scripted_windows`). It loads in place.

---

## 5. Teardown Paths and Memory Reclamation

| Path | `onHide`/`onUnload` | Detach | Surface cascades | Native WebView drop |
| --- | --- | --- | --- | --- |
| Detach | No | — | No | Only if last handle |
| Matched destroy (tag + expected WebView) | No | No | No | When last handle drops (clears delegate & create session) |
| **Page reset** (leaving stack) | `onUnload` on exit | No (parked warm) | No | No |
| **LRU eviction** | **No** | Yes | **No** | Yes |
| **Browser tab / LxApp page discard** | **No** | Yes (lxapp) / No (tab) | **No** | Yes; recreated on activation |
| **Full disposal** | Yes | Yes | Yes (both) | Yes |

### Page reset on leaving the stack (two-phase)

Popping (`navigateBack`), replacing (`redirectTo`), or dropping a pushed page on `switchTab` ends
that page entry while keeping the WebView warm. Reset splits in two halves so off-screen pages
never run mount hooks or queue Logic work speculatively:

1. **Deferred teardown** (delayed 500 ms behind the pop animation): cancels in-flight bridge work,
   resets WebView lifecycle clocks, parks the view on an inert blank document (swallowing
   navigation events), and terminates the outgoing page's Logic service.
2. **Rebuild on next entry** (only when re-entered): creates a fresh page Logic service (restoring
   initial Logic `data`) and, on creation ack, loads the page HTML — **never a WebView reload**. The
   document was installed via HTML string against a logical base URL; `reload()` would refetch raw
   source and lose injected bridge config and nonces.

A per-page transition lock and reset state (pending, awaiting entry, none) serialize the deferred
timer against fast re-entry; entering the page (or in-Logic navigation to it) claims both halves
first. In-Logic navigation and automation evals run **off the worker message pump** so awaiting
page creation or a View round trip never deadlocks queued pump messages.

### LRU eviction and desktop discard

- **LRU eviction**: above tab-bar items + 10 inactive pages, reclaims the oldest page outside the
  protected set (stack, path pins, isolated surfaces; see
  [`lxapp-container.md`](lxapp-container.md#4-page-ownership-navigation-queue-and-stack-rules)) without `onHide`/`onUnload` or surface cascades.
- **Browser tab discard** (desktop): destroys a background tab's WebView while keeping the tab
  state, ID, URL, and sidebar row; stale creates are discarded by creation token
  ([`browser-runtime.md`](browser-runtime.md)) and reactivation reloads the URL.
- **LxApp page discard** (desktop): separate ¼-RAM cap (4–16 live views, ~256 MiB estimate; also
  reclaims eligible pages idle ≥ 10 min) targeting off-stack tab pages of **hidden** mains. Drops
  both the WebView and its create session while keeping `PageInstance`, its Logic service, and
  Logic `data`
  (next show replays `onShow` + `onReady`, not `onLoad`). Policy runs *after* the incoming lxapp is
  shown so arriving tabs are not reclaimed mid-switch.

### Full disposal, capsule close vs termination, and shutdown order

- **Full disposal**: re-entrancy guard → owner cascade → content cascade → `onHide`/`onUnload` →
  detach → cancel view calls → remove from page ownership, path pins, runtime and stack → matched
  destroy → terminate the page's Logic.
- **Capsule close vs termination & admission barrier**: capsule close is a presentation state
  (closed) that may keep Logic alive for recall. Termination permanently retires the
  instance, revokes session API/network access immediately, tears down pages, and drains all queued
  Logic contexts (including queued recreates) so a later open gets a fresh session ID. The
  **admission barrier** (block admission → drain lxapps → resume admission) synchronously blocks
  opens outside a preserved set and stays closed on timeout or cancellation.
- **LxApp shutdown order**: (1) mark the app closing (suppressing per-page Logic termination on
  drop) and clear transient files; (2) cancel pending page resets and **close all surfaces
  (app-closed) before hiding the window**; (3) clear key-event state and hide the window; (4)
  collect all page webtags and WebView handles, cancel view calls, and detach all pages; (5) clear
  page ownership, path pins, runtime records, and chrome layouts (notifying GPU close); (6) run the
  matched destroy for each captured WebView, clear the stack, and terminate the app service.

---

## 6. Key Invariants to Preserve

- **Matched destruction prevents tag-reuse races**: destroy by the captured WebView handle, not by
  tag alone (dropping its create session too) so a delayed teardown never kills
  a replacement sharing the same `WebTag`.
- **Never WebView-reload an `AppPage`**: always reload by loading the page HTML again to preserve
  injected bridge config and nonces.
- **Ingress lock safety**: never re-enter the normalizer's process-wide registry lock on an ingress
  path ([`trusted-control-plane.md`](trusted-control-plane.md#ingress-lock-discipline)).
- **Off-pump Logic waits**: keep in-Logic navigation and automation evals off the worker message
  pump so awaited page creation and View round trips cannot wedge the context.
- **Android retained GPU pages & cold-start gate**: hide a cached GPU page's `SurfaceView` when
  paused or obscured so it cannot cover a newly selected tab; gate cold-start first draw until the
  home page is first ready, with timeout release and detach cleanup (never on warm launches).
- **Apple public API only**: zero `_`-prefixed selectors, undocumented KVC, or WebKit swizzling in
  any build.
