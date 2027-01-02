# Surfaces

The surface model of the host shell and how each kind of host projects it.
Read before changing `lingxia-surface` (the surface graph, arbitration
and the presentation plan), `lingxia-shell` (pins, sidebar actions,
surface menus), the lxapp surface presentation code in `lingxia-lxapp`,
the `lx.nav` / `lx.control` bindings in `lingxia-logic`, or a platform shell. What a
page reads about its own canvas (size class, viewport, insets, hinge) is in
[view-environment-spec.md](view-environment-spec.md); the launch screen is in
[launch-screen.md](launch-screen.md).

[Adaptive layout](adaptive-layout.md) covers sizing and tab bars.
[Desktop shell](desktop-shell.md) covers the sidebar and window chrome.

Signatures are not repeated here: `@lingxia/logic` is the JS surface and the
`lingxia` crate the Rust one. This document fixes the semantics both share.
MUST, MUST NOT, SHOULD and MAY are normative. Each rule is stated once, for
every host.

---

## 1. Model

### 1.1 Principles

1. **One model, many projections.** A phone, a tablet and a desktop show one
   surface graph. Hosts differ only in how they project it.
2. **Content, role and presentation are separate.** Content is what is shown,
   role is how it relates to the main content, and the shell derives the
   presentation from both and from the room it has.
3. **One writer.** Shell chrome has exactly one writer (§5.5). One appId has
   at most one live lxapp instance per main window.
4. **Hide preserves, close destroys**, on every host.
5. **User assets belong to the user.** An app cannot rewrite pins or the
   user's sessions.
6. **One stable root.** The first admitted main is the window's navigation
   root, whatever its content; ordinary tab actions cannot close or move it.

Platforms MAY differ in system controls. They MUST NOT differ in states,
relationships or lifecycle. An app cannot declare a separate shell per
platform.

### 1.2 Terms

| Term | Meaning |
|---|---|
| **surface** | A shell-managed content instance with its role, state and presentation |
| **declaration id** | The stable key of a surface declared in `lingxia.yaml`: the value of its `lxapp` / `url` / `native` field |
| **surface key** | A caller-owned key that selects an additional instance of a declaration that admits several |
| **runtime id** | The id the shell assigns to a live surface. Only the shell and automation see it |
| **main** | A switchable first-class destination; the selected one fills the main area |
| **main switcher** | The shell's list of mains. Desktop shows it as sidebar rows; touch hosts as an app rail |
| **aside** | Companion content beside the selected main: docked when there is room, over the main when there is not |
| **slot** | One container in the aside region. There are two: the side panel and the native slot (§4) |
| **side panel** | The slot that holds lxapp and URL asides as tabs |
| **float** | Short-lived content above the layout: a popover, an overlay or a bottom sheet |
| **window** | A page opened as a separate desktop window. It never enters the main window's surface graph |
| **sidebar** | The desktop's left column: pins, the main switcher, sidebar actions. Expanded, or collapsed to an icon rail |
| **app rail** | A touch host's narrow column that switches between mains |
| **lxapp tab bar** | The tabs an lxapp declares in `lxapp.json` `tabBar` |
| **touch tab bar** | The lxapp tab bar on a touch host in `regular` ([adaptive-layout §4.3](adaptive-layout.md)) |
| **status band** | On Android, one band behind the system status bar while a side panel is docked, in the page's bar colour ([adaptive-layout §4.4](adaptive-layout.md)) |
| **pin** | A user-saved entry for an lxapp or a website (desktop only) |
| **sidebar action** | An entry the writer declares in the sidebar header or footer; activating it runs a callback |
| **home lxapp** | The lxapp `app.controlAppId` names. Its Logic is the Control app: the shell writer and the only caller of the composition APIs |
| **host form** | `desktop` or `mobile`: what machine this is, read by `isDesktop()` / `isMobile()`. A Runner device frame is `mobile`; a Runner desktop preset is `desktop` |
| **touch host** | A mobile host: a phone, a foldable or a tablet, real or in a Runner device frame |
| **smallest width** | A display's short side in dp/pt. It does not change when the device turns |
| **size class** | `compact` or `regular`, from available width ([adaptive-layout §1](adaptive-layout.md)) |
| **hinge** | The fold or crease of a foldable that crosses the window, with its orientation and posture (`flat`, `half-opened`) |

### 1.3 Content

Four provider kinds back a surface. They are `lingxia.yaml` and runtime
details; JS does not pick a provider by kind.

| Content | Identity | Instances | Purpose |
|---|---|---|---|
| `lxapp` | appId | One per appId in a window | A whole lxapp as main, aside or float |
| `page` | owner appId + page name | A new one per open | The caller's own page, as a float or a window only |
| `url` | Normalised first URL | Mains may repeat; asides opened by the API reuse by first URL | A browser tab in the main area or the side panel |
| `native` | Capability name | Set by the declaration; the terminal admits keyed instances | A host provider, such as the terminal or the browser |

JS opens by business domain with `placement` options: pages and URLs
through `lx.nav`, other lxapps through `lx.control.workspace.open(target, { placement })`, the terminal through
`lx.control.terminal.open(options?)`, host-declared surfaces through
`lx.control.workspace.openDeclared(id, options?)`, plugins through
`lx.plugin.open(page, { placement, ... })`. A local file is not a surface:
`lx.openFile(path, { viewer })` shows it in a viewer and returns no handle. The browser's
system pages (bookmarks, history, downloads, settings) are the host-bundled
`app.lingxia.browser` lxapp on a control surface: host chrome opens a page
natively, and only the Control app may open it with `lx.control.workspace.open({ app }, { placement })`. There
is no `native` selector: a native provider is reached only through its
declaration. Every handle carries a `kind` (`page`, `declared`, `app`, `tab`) and the
effective `placement` (`main`, `aside`, `float`, `window`). `window` is a page's alone. A
single `placement` is a requirement: one the host cannot make fails `E_NOT_SUPPORTED`
(`reason: 'placementUnsupported'`), never a silent substitute. An ordered array is the
caller's fallback, and the handle's `placement` says which the host made.

### 1.4 Roles and presentations

There are three roles:

| Role | Meaning | Desktop | Touch host in `regular` | `compact` |
|---|---|---|---|---|
| `main` | A first-class destination | Main area, listed in the sidebar | Main area, listed in the app rail | Full screen |
| `aside` | Companion to the selected main | Docked slot, or over the main | Docked side panel, or over the main | Full screen over the main |
| `float` | Outside the layout | Popover or overlay | Popover or overlay | Bottom sheet or popover |

`window`, `sheet`, `panel` and `sidebar` are presentations, not roles.

### 1.5 Invariants

- One appId has at most one live lxapp instance per main window, in exactly
  one of `main`, `aside` and `float`. It MUST NOT be main and aside at once.
- That instance is the shell presentation. The home Logic is host-scoped: it
  starts with the host and lives until the process exits. Closing the home
  surface destroys only its presentation and View.
- Runtime ids stay inside the shell. Logic addresses a live surface by
  identity — appId, declaration id and key, or its own page or URL key — and
  gets back the same handle object for the surface's whole life.
- A declaration's default instance is its declaration id; an additional one is
  `(declaration id, surface key)`. Equal keys reuse one surface. Different keys
  coexist only where the declaration admits several instances. Provider
  workspace or session ids are not surface identity.
- `placement` is role, not identity. Reopening the same identity with another `placement`
  moves that surface (§3); it never clones it.
- `page` content MUST NOT be an aside. A companion panel is a separate lxapp,
  a native capability or a URL.
- The host owns the window's orientation. A page that declares none follows
  the orientation the host app declares (on Android, its activity's), so
  presenting such a page never rotates the device.
  A full-screen video overrides the page orientation to match its picture only
  while the display's shorter side is below 600 dp, pt or vp, including across
  folds and in split windows.
- Page navigation is per page instance: a route may be on the stack more than
  once with different params, and opening a page creates a new instance.
- The URL duplication policy affects browser-tab reuse only. Navigation and
  redirects never change a URL surface's identity.
- A toast, modal, action sheet or picker is drawn above every surface open
  when it is shown (main, aside, float or window), whichever page raised it.
  The system-level viewers (media preview, camera, document viewer, file
  chooser, the in-app browser) are drawn above those. On macOS and Windows the
  media preview is itself a window overlay, opened over the feedback layer; a
  feedback layer that first opens while a preview shows draws above it.

### 1.6 Crate boundaries

- `lingxia-shell` owns user and writer state: sidebar actions and their
  generations, pins and the combined pin limit, surface menu composition,
  versioned stores and stable-id routing.
- `lingxia-surface` owns the presentation graph: main identity and order, the
  switcher snapshot, asides and slots, focus, visibility, size class, aside
  admission and the presentation plan. It knows nothing of pins, bookmarks,
  sidebar actions or providers such as the terminal.
- The `lingxia` crate joins the two: a sidebar action or a menu intent becomes
  a graph change or a host capability call.
- Logic parses JS declarations and owns generation-scoped callbacks.
- Platform shells render resolved plans and snapshots and report stable ids.
  They MUST NOT reinterpret targets, reuse or lifecycle.

---

## 2. Lifecycle, reuse and errors

### 2.1 Lifecycle

```text
created -> visible <-> hidden -> closed
```

- `show()` displays the instance; it is idempotent.
- `hide()` hides it and keeps the View, Logic, scroll, form and session state;
  it is idempotent. A hidden surface takes no layout space but may receive
  messages.
- `close()` destroys the instance and releases its runtime id; repeating it is
  idempotent. After `closed`, `show()`, `hide()` and messaging fail with
  `E_INVALID_STATE` (`surfaceClosed`).

Mains:

- `show()` selects the main.
- The shell hides the previous main when the user switches. A main handle
  cannot be hidden explicitly: `hide()` fails with `E_INVALID_STATE`
  (`rootSurfaceLocked`), so a main is always selected.
- `close()` on the stable root fails with `E_INVALID_STATE` (`rootSurfaceLocked`).
- Closing another main removes its switcher item and destroys its provider
  instance; closing the selected one selects an adjacent main. A tray-only host starts
  with zero mains. Measuring its hidden shell never opens one.
- An overlay page with role `Main` joins the switcher when a root exists.
  Without a root it gets its own window and window dismissal rules.
- The window close button never closes the root. On macOS it hides the window
  and the Dock icon restores it. On Windows it hides the window when a tray
  item exists and quits otherwise.

Children of a slot:

- `show()` selects the child and shows its slot.
- `hide()` on the active child selects the most recently used other child; with
  none, the slot hides.
- `close()` destroys only that child. Closing the last child closes the slot.

### 2.2 Reuse

| Content | Reopening |
|---|---|
| Declared surface | The unkeyed declaration is one instance; `(declaration id, key)` reuses a keyed one where the declaration admits keys |
| lxapp | One per appId in the window. Reopening focuses it (§3.2 for a reopen naming another role) |
| page | Always a new instance |
| URL main | Handed to the browser; duplicates allowed |
| URL aside | An API open reuses the tab with the same normalised first URL; the browser UI may still duplicate |

URL normalisation unifies scheme and host case, default ports and the empty
path. Query and fragment are part of the key. One implementation serves every
platform.

A new `page` or `params` on a reused lxapp is asked of its App `onOpen`, and
the page then opens in the stack it has, in the role it has: never as a second
instance. Its launch lifecycle does not run again. A declared start page asks
nothing (`LxAppStartupOptions::start_only`). Other follow-up data goes by
messaging.

A tray-only host opens the float's lxapp at launch and prepares its page even when hidden.
Each session resolves the float's declared start against the installed app,
subject to `onLaunch`'s page choice. A hidden page can receive `onLoad`.
App and page receive `onShow` only when the panel appears. A toggle restores
the current page. Links, notification taps and explicit opens targeting it
use that same stack and show the panel. The tray app is current when no other
lxapp is on the stack. A switch between mains leaves the panel alone.
If a main takes over the same lxapp, it keeps that stack and subsequent
activations focus the main.

On macOS a tray toggle keeps the page mounted while hidden. The panel can
order in as soon as the View holds a frame for the current size and appearance.
Waiting for an on-screen present here would depend on the window already being
visible. A WebView reports document paint instead. A failure or a 2 s wait
for the native view shows the recovery action. A late view replaces it automatically.
Once mounted, wait up to 300 ms for a current frame. Keep the outgoing page
until the swap. A redirect inherits a pending activation until the panel
appears or the user dismisses it.

### 2.3 Open pipeline

Every host processes an open in this order:

1. check the caller, the selector, the URL scheme and domain, the platforms
   filter and the capability;
2. merge defaults: runtime options, then the `lingxia.yaml` declaration, then
   capability metadata, then shell defaults;
3. arbitrate reuse, role moves and conflicts (§2.2, §3);
4. create or focus the instance and assign its runtime id;
5. admit it to the layout ([adaptive-layout §1.3](adaptive-layout.md)), which decides its presentation and size;
6. return the handle.

Platform shells consume the result. They MUST NOT change permission, reuse or
lifecycle.

### 2.4 Errors

`code` alone tells a caller what to do; `reason` is present where one code
covers several causes. Names are those of `@lingxia/logic`.

| Code | `reason` | When |
|---|---|---|
| `E_INVALID_ARG` | — | A malformed option, an unknown `placement` or one the target does not take, a surface option without a `placement`, `edge` without an aside, a bad size, a URL that is not `https:` or an allowed `file:`, a malformed sidebar-action generation (§5.6), a `key` on a declaration whose provider has no keyed instances |
| `E_INVALID_STATE` | `tabAlreadyOpen`, `stackFull` | `lx.nav.go` to a tab already on the stack, or onto a stack of ten pages |
| `E_PERMISSION_DENIED` | — | A composition call from an lxapp other than the Control app; a URL whose domain the lxapp's security policy does not allow |
| `E_PERMISSION_DENIED` | `appUnderMaintenance`, `appSuspended` | The operator has taken the target lxapp down |
| `E_NOT_FOUND` | — | No such declaration, page, tab or sidebar action |
| `E_NOT_SUPPORTED` | `placementUnsupported` | The host cannot realize the placement: a window on a host without windows, or moving a live lxapp on a host that cannot |
| `E_INVALID_STATE` | `appOpenInOtherRole` | The lxapp is live in another role and cannot move there: on another channel, only inside another surface's app navigation, or `lx.nav.go({ app })` to an lxapp docked as an aside |
| `E_INVALID_STATE` | `rootSurfaceLocked` | Hiding a main; closing the stable root; moving the root out of main |
| `E_INVALID_STATE` | `surfaceClosed` | Any call on a closed handle |
| `E_INVALID_STATE` | `appClosed` | The lxapp that asks is not open: `closed` of its own page or tab gives `appClosed`, that of another lxapp's sheet `opener` |
| `E_INVALID_STATE` | — | Another open or move of the same lxapp is in flight |
| `E_INVALID_STATE` | `tabBarNotDeclared` | `lx.app.tabBar.update` in an lxapp without a tab bar |
| `E_INTERNAL` | — | The host failed to open what it accepted |

A refused open changes nothing: a bad `page` or channel is rejected before an
lxapp moves.

---

## 3. Moving a surface between roles

A move keeps the live instance: an lxapp keeps its Logic, page stack and
WebViews and sees one `onHide` / `onShow` pair, never a restart; a URL tab keeps
its tab id and document; a terminal keeps its PTYs, working directory and
processes. The handle the caller holds reports the new `placement`.

### 3.1 The moves

**Promote** (aside to main). The surface leaves its slot, is appended to the
main switcher and is selected. Triggers:

- dropping an aside tab on the sidebar, or the tab menu's **Open in Main
  Area** ([adaptive-layout §2.2](adaptive-layout.md)), which is also how a touch host promotes;
- a Pin of an lxapp that is live as an aside ([desktop-shell §1.3](desktop-shell.md));
- `lx.control.workspace.open({ app }, { placement: 'main' })` or `lx.control.workspace.openDeclared(id, { placement: 'main' })`.

**Demote** (main to aside). The surface leaves the switcher, its neighbour is
selected, and it joins the side panel (or, for a native provider, the native
slot). Triggers:

- dragging a sidebar group onto the inline-end band of the main area ([desktop-shell §1.2](desktop-shell.md));
- a content-provided placement item, such as an lxapp's **Open in Side
  Panel**;
- the built-in **Move to Aside** menu item, which the shell adds to a non-root
  main's menu only in `regular` and only when the content offers no placement
  item of its own (its own item re-hosts the live page first);
- `lx.control.workspace.open({ app }, { placement: 'aside' })` or `lx.control.workspace.openDeclared(id, { placement: 'aside' })`.

The stable root never moves; asking fails with `E_INVALID_STATE` (`rootSurfaceLocked`).
Ephemeral browser tabs belong to their opener and cannot be
moved.

### 3.2 A reopen that names a role

- An explicit `placement` that differs from the live role moves the surface there.
- A reopen without a new role — a sidebar action reopening a
  declaration, a notification or menu target, a Pin — focuses the live surface
  in the role it has. It never puts back the declared role over one the user
  chose by dragging.
- A notification or menu target naming an lxapp docked as an aside shows that
  aside and opens the page there; it does not fail for want of the main.
- An lxapp live only inside another surface's app navigation, or on another
  channel than the one asked for, cannot move: `E_INVALID_STATE` with
  `appOpenInOtherRole`.
- A host that cannot move a live lxapp refuses before any state changes:
  `E_NOT_SUPPORTED` with `placementUnsupported`.

### 3.3 Serialisation

A move holds the lxapp's open guard, so it never interleaves with an open, a
restart or another move of the same app. A drag or menu move runs on the UI
thread and never waits for the guard, since an open holding it may be waiting
on that thread: while the guard is held, the gesture is refused. A refused move
restores the app's region only if no close has cleared it meanwhile.

---

## 4. Slots

The aside region has two slots:

| Slot | Holds | Several children |
|---|---|---|
| side panel (`panel`) | lxapps and URL tabs, mixed, in open order | One strip; one tab per appId; API URLs reuse by first URL |
| native | Instances of native declarations, such as the terminal | One strip; the default instance plus keyed ones where supported |

The slot APIs also accept `lxapp` and `browser` as names of the side panel.

- Switching tabs hides and shows; only an explicit close destroys content.
- A terminal surface is one workspace that may hold several PTY tabs. Keyed
  terminal surfaces are separate workspaces, shown as separate slot children or
  mains; switching never stops their PTYs.
- A slot's edge is the edge of the child placed most recently. Left and right
  slots are full height; top and bottom slots span the main's width only. With
  two slots on one edge, the later one sits further out. Slots cannot be
  dragged to another edge.

---

## 5. Declarations and runtime

### 5.1 Build and access

Declarations in `lingxia.yaml` set availability, providers and defaults.
They do not gate dynamic lxapps, pages or URLs. `lingxia build` compiles the
declarations into `ui.json` and removes references to surfaces excluded by
the platform filter. Declared pages belong to the home lxapp, take the
float role and use `declared:<page-name>` so tray and sidebar reopens
reach the same instance. Runtime floats need no tray.
The build enforces the `controls: content` rule in [desktop-shell §1.5](desktop-shell.md).

The host checks the caller's identity independently of the namespace.
An unauthorized declaration request returns `E_PERMISSION_DENIED` with
`notControlApp`. Process capabilities belong to `lx.host`. The default
slot for collapse and restore is the side panel. A failed leave or URL open can return
`E_INTERNAL`. Sheet opens can fail with `E_PERMISSION_DENIED`.

### 5.2 Opening

- On Android and HarmonyOS a `panels` declaration of lxapp content opens as an aside: the
  native side has the runtime add the graph node and open the lxapp as that panel, and
  Android hosts it in the side panel. A native declaration or another role answers
  `E_NOT_SUPPORTED` there.
- A float lxapp needs a declaration for its tray anchor, dismissal and
  presentation. Reject full routes as target page names. The channel defaults
  to release. Install newer versions before opening and refuse older ones.
  Resolve the preferred aside edge when the call arrives, using the display
  language for `start` and `end`. The default is `end` unless a native
  capability specifies another.
- A float without a size hint takes its host's default ([desktop-shell §1.2](desktop-shell.md)); it is centred,
  non-modal and dismissed by a tap outside, and in `compact` it is a bottom
  sheet whatever its position. A window defaults to 960 × 720 dp/pt, clamped
  to the work area. Sizes are hints, clamped by
  admission ([adaptive-layout §1.3](adaptive-layout.md)); a non-finite, negative or malformed size fails with
  `E_INVALID_ARG`, while too little room degrades instead of failing. On a touch host,
  a float is placed again from its original hints when its window changes size.
- The standard close button is circular and sits over the content.
  On a touch host a plugin page's drawer that native code opens
  leaves 56 dp/pt beside it, measured on the narrower side of the screen. On iOS, which has no
  Back, so does every float of full height at a side that only a tap outside closes. A float
  with `dismiss: 'none'` needs it or its own close path. A modal float blocks
  input to what it covers ([adaptive-layout §2.4](adaptive-layout.md)) and restores focus on close.
- An explicit `placement` changes only the live instance, never the declaration or the
  role later opens default to.
- Enforce the lxapp domain policy even for host-authorized file URLs.
  Host-wide Settings is native chrome. Handing a URL to the system still
  passes the host's scheme allowlist.

### 5.3 App navigation and App Surfaces

Closing a main destroys its app stack. Reopening a declared main uses the
declaration again.
A surface opened as main is a parallel workspace with its own runtime id, item,
role and handle. App navigation is sequential inside the selected surface and
never creates or moves a shell item; the app on top of the stack changes, the
surface does not. Navigating to the lxapp already running is a no-op.
Navigating to an lxapp docked as an aside fails with `E_INVALID_STATE` (`appOpenInOtherRole`) rather
than moving or cloning it.

### 5.4 Handles and messaging

- A move or drag updates placement on the same handle. Sheet show, hide
  and focus requests fail with `E_NOT_SUPPORTED`.
- The shell owns an unnamed browser group's lifetime. A built-in page's
  handle reports identity only.
- Page surfaces have instance-bound messaging: messages address one instance,
  never broadcast by appId or page name, and replies return to the opener's
  handle. A native surface has messaging only when its capability declares it.
- Automation reads each runtime id's owner from `surfaceLayout().identities`.

### 5.5 Shell writer

- On a host with Logic, the Control app is the writer, through `lx.control` and
  the composition calls of `lx.control.workspace`. Host Rust does not write the same state
  in parallel.
- On a host without Logic, host Rust is the writer through an equivalent
  `lingxia` facade with the same states and errors.
- The writer declares sidebar actions (§5.6) and drives window controls
  under `controls: content`. Its display overrides outrank the registry and
  `lxapp.json` and are stored per service environment.
- Where they do not render (touch hosts), writer declarations still validate.

### 5.6 Sidebar actions

A sidebar action is never selected. Whatever its callback opens owns its own
state. The shell controls layout. Apps cannot set weight, colour, size or row.

Resolve icons through the lxapp's sandbox before handing them to the host.
Tint templates with muted shell text and dim disabled icons. The host never
draws a fallback glyph or infers a target.

Validate the full generation, including patches, before touching handlers or
chrome. A header value is invalid. Name offending ids in validation errors.
Replace, update and remove commit at call time in call order. Failures reject
the promise. Replacing a generation unregisters its callbacks. The shell
never displays entries before their callbacks exist. An explicitly empty
generation differs from an absent writer.

### 5.7 Shell routes for trusted pages

The browser's system pages and the Control app use these routes.
`shell.{pins,watchPins,pinSite,updateSitePin,unpin,reorderPins}` are
`ControlAppOrSurface`; the other browser routes are `ControlSurfaceOnly`:

- `shell.pins` / `shell.watchPins` return `{ items, max }`: the ordered
  `{ kind: 'lxapp', key } | { kind: 'site', id, url, title }` list and the
  combined limit. Read `max` rather than counting rows, since lxapp pins share
  it.
- `shell.pinSite({ url, title? })`, `shell.updateSitePin({ id, title })`,
  `shell.unpin({ kind: 'lxapp', key } | { kind: 'site', id })`, and
  `shell.reorderPins({ items })` mutate the persisted mixed list. Pinning past
  the limit fails with `SHELL_PIN_LIMIT` and `data.max`, so the caller
  localises the message. Automation reorders with the full list from
  `shell.pins`.
- Bookmarks (groups, ordering, Netscape HTML import/export) live in the browser
  web UI lxapp (`app.lingxia.browser`), not in the host shell.
- The host keeps the process's last 25 closed website tabs; the desktop
  reopen-closed-tab shortcut (Cmd/Ctrl+Shift+T) restores the latest. Private tabs, aside tabs and
  window surfaces are not recorded.
- A replacement web UI is a host-bundled lxapp whose `appId` is
  `app.lingxia.browser`; a downloaded one is never a control surface.

---

## 6. Persistence

| Data | Rule |
|---|---|
| Main window | Normal size and position and the maximized state, saved at the end of a move or resize, on close and on quit; on restore clamped to the nearest screen's work area, then maximized again on first show |
| Sidebar | Width and expanded / rail state |
| Pins | The user's ordered mixed list |
| lxapp groups | The user's collapse; an API hide is rebuilt by the app |
| Aside geometry | Each slot's edge and size; on a touch host the side panel's divider ratio |
| Sidebar actions | Not persisted |

- Asides restore their geometry, never their content. After a restart the
  writer decides what to reopen; the shell does not bring back companion content
  with side effects on its own.

---

## 7. Naming

Code uses these roots; only the case changes between languages (Rust
`snake_case`, TS `camelCase`, YAML lowercase). Synonyms are not used.

| Term | Root | TS / JS | Not |
|---|---|---|---|
| surface, handle | `surface` | `AnySurface`, `AppSurface`, `DeclaredSurface`, `PageSurface`, `TabSurface` | view, panel |
| YAML content | `lxapp / page / url / native` | not JS selectors | render |
| surface key | `key` | `key` | instanceKey, workspaceId |
| runtime id | `surface_id` | not in Logic; automation `surfaceLayout().identities` | — |
| app navigation | `navigate_to_app / navigate_back_app` | `nav.go({ app })`, `nav.leaveApp` | navigateToLxApp, nav.go({ app }, { placement }) |
| role | `role` | `SurfacePlacement` (with `window`) | mode, kind |
| main | `main` | `'main'` | primary, home tab |
| aside, slot | `aside / slot` | `'aside'` | panel as a role |
| side panel | `panel` | slot name `panel` | lxapp slot, browser slot |
| role moves | `promote / demote` | — | — |
| errors | `E_*` | verbatim | per-platform names |
