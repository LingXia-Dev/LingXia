# Shell UI

The surface model of the host shell and how each kind of host projects it.
Read before changing `lingxia-surface` (the surface graph, arbitration
and the presentation plan), `lingxia-shell` (pins, sidebar actions,
surface menus), the lxapp surface presentation code in `lingxia-lxapp`,
the `lx.nav` / `lx.control` bindings in `lingxia-logic`, or a platform shell. What a
page reads about its own canvas (size class, viewport, insets, hinge) is in
[view-environment-spec.md](view-environment-spec.md); the launch screen is in
[launch-screen.md](launch-screen.md).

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
3. **One writer.** Shell chrome has exactly one writer (§11.5). One appId has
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
| **slot** | One container in the aside region. There are two: the side panel and the native slot (§5.1) |
| **side panel** | The slot that holds lxapp and URL asides as tabs |
| **float** | Short-lived content above the layout: a popover, an overlay or a bottom sheet |
| **window** | A page opened as a separate desktop window. It never enters the main window's surface graph |
| **sidebar** | The desktop's left column: pins, the main switcher, sidebar actions. Expanded, or collapsed to an icon rail |
| **app rail** | A touch host's narrow column that switches between mains |
| **lxapp tab bar** | The tabs an lxapp declares in `lxapp.json` `tabBar` |
| **touch tab bar** | The lxapp tab bar on a touch host in `regular`: a floating tab bar or a tab column (§8.3) |
| **status band** | The system status bar painted as one band in the sidebar colour, the host theme's `shell` (§8.4) |
| **pin** | A user-saved entry for an lxapp or a website (desktop only) |
| **sidebar action** | An entry the writer declares in the sidebar header or footer; activating it runs a callback |
| **home lxapp** | The lxapp `app.controlAppId` names. Its Logic is the Control app: the shell writer and the only caller of the composition APIs |
| **host form** | `desktop` or `mobile`: what machine this is, read by `isDesktop()` / `isMobile()`. A Runner device frame is `mobile`; a Runner desktop preset is `desktop` |
| **touch host** | A mobile host: a phone, a foldable or a tablet, real or in a Runner device frame |
| **smallest width** | A display's short side in dp/pt. It does not change when the device turns |
| **size class** | `compact` or `regular`, from available width (§4) |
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
5. admit it to the layout (§4.3), which decides its presentation and size;
6. return the handle.

Platform shells consume the result. They MUST NOT change permission, reuse or
lifecycle.

### 2.4 Errors

`code` alone tells a caller what to do; `reason` is present where one code
covers several causes. Names are those of `@lingxia/logic`.

| Code | `reason` | When |
|---|---|---|
| `E_INVALID_ARG` | — | A malformed option, an unknown `placement` or one the target does not take, a surface option without a `placement`, `edge` without an aside, a bad size, a URL that is not `https:` or an allowed `file:`, a malformed sidebar-action generation (§11.6), a `key` on a declaration whose provider has no keyed instances |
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
  Area** (§5.3), which is also how a touch host promotes;
- a Pin of an lxapp that is live as an aside (§7.3);
- `lx.control.workspace.open({ app }, { placement: 'main' })` or `lx.control.workspace.openDeclared(id, { placement: 'main' })`.

**Demote** (main to aside). The surface leaves the switcher, its neighbour is
selected, and it joins the side panel (or, for a native provider, the native
slot). Triggers:

- dragging a sidebar group onto the inline-end band of the main area (§7.2);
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

## 4. Size class and the layout decision

One procedure turns a window into a layout. Every host runs it; §7 to §9 say
how each host draws the result.

### 4.1 Constants

| Name | Value | Use |
|---|---:|---|
| Compact boundary | 600 dp/pt | `compact` below, `regular` at or above |
| Hysteresis | 24 dp/pt | How far below the boundary `regular` holds |
| Sidebar width (budget) | 220 dp/pt | What the budget reserves for an expanded sidebar |
| Rail width | 56 dp/pt | Icon rail and app rail |
| Sidebar budget | 820 dp/pt | Sidebar width plus the compact boundary: the free width an expanded sidebar needs |
| Main minimum | 360 dp/pt wide | Width aside admission always leaves the main (owned by `lingxia-surface`; hosts read this value) |
| Aside minimum | 240 dp/pt wide; 180 high at top or bottom | Narrowest docked aside |
| Visible slots | 2 in `regular`, 1 in `compact` | Ceiling on docked slots |
| Portrait ratio | 1.2 | Height over width at which a touch host is clearly portrait |
| Floating tab bar, phone tab capsule | cell (W − 40) ÷ n within 56–96 / 64 high / 4 padding / 32 radius / 16 margin dp/pt | Touch tab bar, floating shape; a phone's `immersive` bottom bar |
| Tab column | 80 dp | Touch tab bar, column shape |
| Touch side panel minimum | 320 dp | Narrowest side of a touch host's main / side-panel split |
| Phone tab slots | 5 | Bottom tab bar slots before **More** |

An aside that asks for no size gets its host's default, and grows no further
than its host's maximum (§7.2).

### 4.2 Inputs

- **W**, the available width: the main window's client area on a desktop, the
  app window on a touch host, the simulated screen in a Runner device frame.
- **H**, its height.
- **Smallest width** of the display (§1.2).
- **Host form**: desktop or mobile.
- **Mains**: how many there are, including web tabs and pins on a desktop.
- **Asides**: each slot's edge, requested width, and whether it is collapsed.
- **Sidebar preference**: whether the user collapsed the desktop sidebar.
- **Tab bar**: whether the presented main is on a tab page, and how many tabs it
  shows.
- **Hinge**: position, orientation and posture, when one crosses the window.

### 4.3 Procedure

1. **Size class.** `regular` when W ≥ 600, else `compact`. A `regular`
   window stays so until W < 576; the hysteresis lies below 600 only, since
   600 is the full width of many tablets. The first measurement decides
   alone. Until it a page is `compact`; the shell is laid out as `regular`,
   so what a launch docks is not first shown as an overlay.
2. **Host kind.**
   - Desktop host form: the desktop shell (§7), in either size class.
   - Mobile host form with smallest width ≥ 600 and size class `regular`: the
     touch host in `regular` (§8).
   - Any other mobile host: the phone projection (§9). A phone stays here when
     it turns sideways, though its width is then `regular`.
3. **Asides.** The workspace is W less the sidebar or rail. Reserve the main
   minimum from it. Take the slots in most-recently-used order, skipping empty
   and collapsed ones, until the ceiling is reached:
   - in `compact`, the slot is admitted as a full-screen overlay;
   - a left or right slot is admitted when the aside minimum still fits;
   - a top or bottom slot spans the main's width and always fits;
   - a slot that does not fit stays alive and hidden, and a smaller older slot
     is still considered.

   On a desktop an admitted slot gets its requested width, clamped between
   the aside minimum and its host's maximum; on a touch host the side panel
   splits the content area instead (§8.5). When the user explicitly opens an aside that
   was not admitted, it covers the main as an overlay and hides again when the
   user returns to the main. Admission is a ceiling: crossing into `regular`
   does not by itself fill the slots.
4. **Sidebar** (desktop). The free width is W less the widths of the docked,
   expanded left and right slots. The sidebar is expanded when the free width is
   at least the sidebar budget and the user has not collapsed it; otherwise it
   is the icon rail. A `compact` desktop window always shows the rail. With a
   single main whose lxapp has no tab bar there is no sidebar.
5. **App rail** (touch host in `regular`). None with one main; the rail with
   several.
6. **Tab bar shape** (§6.2). On a touch host in `regular`: the floating tab bar
   when the screen's H ≥ 1.2 × W and the main shows at most five tabs, else
   the tab column. On a phone: the bottom tab bar.
7. **Status band** (touch hosts). Present while a side column — the tab column,
   the app rail or an expanded sidebar — is visible.
8. **Hinge.** When the host reports a vertical hinge, a docked side panel
   beside it puts its divider on the hinge. A horizontal hinge in the `half-opened` posture reaches the page
   unchanged; the host does not crop the page to one half.

Outputs: the size class; `canDock`, which is true when the size class is
`regular` and false otherwise or before a layout exists; the sidebar or rail
form; each slot's visibility, size and overlay state; the tab bar shape; the
status band; and each page's viewport. What a page reads of them is in
[view-environment-spec.md](view-environment-spec.md). A page's own size class comes from its own
viewport, so a narrow aside in a `regular` window reads `compact`. Crossing
the sidebar budget never changes a size class.

### 4.4 Worked examples

**Phone, 393 × 852 dp.** W = 393: `compact`. Smallest width 393: phone
projection. No sidebar, no rail. The main is full screen with the bottom tab
bar. An aside opens full screen over the main; `canDock` is false. Turned
sideways (W = 852) the size class is `regular` and the projection is still the
phone's.

**Tablet, 1024 × 1366 dp, two mains, no aside.** W = 1024: `regular`.
Smallest width 1024: touch host in `regular`. Two mains: the 56 dp app rail,
leaving a 968 dp main. H / W = 1.33 ≥ 1.2 and the main shows four tabs: the
floating tab bar at the main's leading bottom corner. The rail is visible, so
the status band is on. Turned to 1366 × 1024 with one main and the side panel
open: no rail; H / W = 0.75, so the tab column; the panel docks at half the
width, 683 dp, and the tab column moves to the main's left edge. The main's
pages are 683 − 80 = 603 dp wide and read `regular`.

**Open foldable, 784 × 820 dp, vertical hinge at x = 392, one main, a side
panel open, the host reporting the hinge.** W = 784: `regular`. Smallest width 784: touch host in `regular`.
One main: no rail. H / W = 1.05 < 1.2: the tab column, 80 dp. The side panel
docks with its divider on the hinge, so it takes the right leaf (392 dp) and
the main the left; the tab column moves to the main's left edge. The main pane
is 392 − 80 = 312 dp and its pages read `compact`. The tab column is visible,
so the status band is on.

---

## 5. Asides and the side panel

These rules hold wherever a slot is docked. §5.6 says where each host puts it.

### 5.1 Slots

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

### 5.2 The strip

- **A docked slot always shows its strip, even with one child.** The strip is
  where switching, closing, the tab menu and dragging out live; hiding it would
  remove them and make the region jump when a second child arrives. With one
  child it reads as a plain header — icon, name, "···", ✕ — without chip fill,
  hover wash or divider, and becomes tab chips at the same height when a
  sibling arrives.
- Every slot uses one tab component: a title tab with flared outline, bottom
  aligned, hover wash and separators between tabs, carrying icon, title and
  close. An lxapp shows its icon and name, a URL tab its favicon and page title.
- Tabs keep open order and cannot be reordered (dragging a tab onto the
  sidebar promotes it, §3.1). Under pressure tabs drop their text, then the
  strip scrolls; tabs never shrink to slivers.
- The strip has no create entries and no strip-level menu: no "+", no strip
  "···". Content enters a slot through the open API, sidebar actions or the
  sidebar's browser "+".

### 5.3 The tab menu

Each tab has one menu, reached by its "···" button (space always reserved;
shown on hover, always on a one-child header) and by right-click. In order:
the content's identity header; **Open in Main Area** (§3.1);
the content's own section (a URL tab's page actions — bookmark, pin, copy link,
open externally; an lxapp's More actions); **Close**. Collapse and maximize
are strip controls and stay out of the menu.

### 5.4 Collapse, overlay and maximize

- **Collapse** hides a slot without closing anything. The lxapp child it showed
  gets page `onHide`, and `onShow` when the slot is restored with that child
  still active; Logic and the WebView stay alive.
- A collapsed slot with content leaves a handle at its edge: a slim tongue,
  12 × 56 pt, vertically centred, flush with the window edge, its ends sloped
  8 pt, in the separator colour with the accent on hover and no icon. Its
  tooltip names the content; from two tabs it shows their count. Clicking it,
  or opening or focusing a child, restores the slot.
- On a phone the tongue sits on the panel's edge, flush with the physical edge,
  at the clear position nearest the middle: a housing or cutout on that edge
  pushes it along the edge, past the bars and rounded corners reserved at each
  end. Only when no clear stretch holds it does it centre and inset to the safe
  area. Where the platform names the housing's side but not its extent (iOS),
  that whole edge counts as blocked. Its hit area moves with it, and the move
  is part of the rotation's layout. The strip and content keep their own
  safe-area insets.
- A slot with content but no room to dock is never silently absent: an explicit
  open shows it as an overlay over the main, and while hidden it keeps the same
  handle, whose click shows the overlay again. Widening the window docks it. A
  slot whose children were all hidden by their app has no handle, and a handle
  never reveals a hidden child.
- **Maximize** covers the main area and does not change the role. At most one
  slot per window is maximized; the plan marks it `maximized` and `overlay`, so
  hosts draw it as any overlay. It restores on the second toggle, a main
  switch, or the slot collapsing or losing its last child. The content is told
  only its new size. The main and other docked slots keep their frames and get
  no lifecycle event. Focus moves into the maximized slot's page and back to the
  main page on restore. The control sits left of the collapse control; an
  overlay that already covers the main does not offer it.

### 5.5 Content inside a slot

- An lxapp aside shows its page navigation bar below the strip only while Back
  or Home has somewhere to go. At the root of its stack the bar takes no height
  unless Home is offered (a landing page that is neither initial nor a tab);
  `navigationBar: 'none'` never shows it. Page titles never move into the
  strip.
- An lxapp with a tab bar can always be an aside. On its tab pages the
  framework draws the tab bar as a 28 pt row of page tabs under the navigation
  bar (§6.2).
- A URL tab active in the side panel has a bar under the strip with history
  navigation and refresh; its title tab, menu and close are the strip's. It
  MUST NOT offer address editing or user-created tabs; a host MAY show the
  current URL read-only when there is room. "Open in main browser" promotes the
  current URL tab only.
- A float an aside lxapp opens anchors to that aside's region, not the main.
- On a desktop host a float an lxapp opens hides when that lxapp leaves the screen and returns
  with it, as it was. The lxapp is on screen in the main, in an open aside, in a window of its
  own, or while a page of it that the host opened lies under the float. The host's own floats
  stay whatever is in front. A touch host shows every open float.
- Whatever an app opens, a float included, brings a window that is minimized, closed or hidden back
  when it answers a press on the tray, a banner or a link, or when the app is the active one. Else
  the window stays put away, and a float waits as one whose lxapp left the screen, and shows with
  the window. A float the app opens by itself behind another program stays there, over its own
  window, and takes no keyboard.
- A window that is on screen comes over another program for the same presses, and for one thing
  the app does by itself: `lx.control.workspace.open` or a declared surface puts something new into
  the main area or the side panel, an lxapp once its page shows. What shows there already stays
  behind, however it got there, and so do an lxapp shown by `lx.nav.go({ app })`, the main left by
  a close and the one left by a move to the side. `lx.control.activate()` brings the app in front
  at any time. A dev session keeps the window behind in all these cases.
- The layout lists the floats lowest first, as they were opened. A press raises a float over the
  others, for its return with the lxapp too; one that lies under a modal float, or is modal,
  stays where it is.
- On a desktop host a float covers its lxapp's card and never the sidebar, whatever its options:
  only the host's own cover and drawer take the whole window. Its ground comes at once, dimmed
  when modal; the float comes with its first content, or after 1 s with a spinner, from the edge it lies at
  (centred: it fades in).
- On Windows the window's buttons over a cover lie on a plate in the window's colour, so they are
  readable on any picture. Over a drawer, which only dims the window, they have none.
- Each exposed side of a float or sheet has a soft shadow and a one-pixel hairline above the
  page in the host theme's current `line-on-overlay`. A side flush with its region has neither.
  Windows uses the system frame.
- A press on the ground closes a float that a tap outside closes, and does nothing else. A press on the
  sidebar never closes one. Under a modal float the card gets no press, no key and no screen
  reader; the sidebar and the window's buttons work.

### 5.6 Keys and Back

- Back acts on the page stack of the region that has focus: an aside page pops
  its own stack, never the main's.
- The keyboard Back is Backspace on macOS and Alt+Left on Windows. A text field
  with the focus keeps it. In a View page it closes an open dialog or popover
  first, and a page cannot bind it. A WebView page keeps it while it has a modal
  open or when it prevents the key's default. A browser tab goes back in its own
  history. A float has no keyboard Back.
- Cmd+Option+\ (Ctrl+Alt+\ on Windows) collapses the side panel or restores it
  (as an overlay when it cannot dock), wherever focus is. Focus moves into the
  aside page when it returns and back to the main when it goes.
- Escape in a maximized aside's page, or in the shell, returns the aside to its
  dock; it never collapses it.
- Escape that neither the page, a text field nor a dialog of the page took closes the front
  float a tap outside would close. One with `dismiss: 'none'` stays. A held key closes one.
- System Back and edge-swipe Back on a touch host act on the topmost region: an
  overlaid slot is dismissed whole (§9.2) before the main's stack pops. In a float they go to its
  page. An open dialog, back handler or leave guard takes them, else the float closes.
  A cover asks only its page's back handler and
  stays; Back then backgrounds the host, and the edge swipe of iOS does nothing.

### 5.7 Where each host puts the slots

| | Desktop | Touch host in `regular` | `compact` |
|---|---|---|---|
| Side panel | Docked at its edge; user-resizable | Docked at the right, sharing the content area through a divider (§8.5) | Full screen over the main |
| Native slot | Docked at its edge | As the side panel | Full screen over the main |
| No room to dock | Over the main pane | Over the main pane | — |
| Collapsed or dismissed | Edge handle | Edge handle | Edge handle |

---

## 6. The lxapp tab bar

### 6.1 One model

An lxapp declares two to ten tabs in `lxapp.json` `tabBar`, each with a page,
label and icon. Every host shows the same items, selection, badges and red
dots. `lx.app.tabBar.update` patches items, badges and visibility. The bar has
no colour configuration: its colours are theme roles (§6.4), and a `style`
field is rejected (`E_INVALID_ARG`). An lxapp without a tab bar gets `E_INVALID_STATE` with
`tabBarNotDeclared`.

- `visibility: 'hidden'` hides the bar wherever it is projected; on a desktop
  it hides the expanded rows and disables the chevron. `'auto'` clears that and
  expands. The user's chevron toggles a separate user collapse and never
  overrides an API hide.
- The bar shows only while the presented main is on a tab page. A non-tab page
  hides it on touch hosts; on the desktop the rows stay expanded and no item is
  selected (§6.3), because the sidebar is a persistent navigation region.
- A tab without `label` is never a blank cell or an empty menu row: macOS shows
  the icon alone, named from its page path for tooltip, accessibility and
  pop-up; Windows, whose rows are text only, shows the page's title, else its
  page name.

### 6.2 Projections

| Host | Where the tabs go |
|---|---|
| Desktop, expanded sidebar | Child rows under the lxapp's group header (§7.2) |
| Desktop, icon rail | A page panel that floats out from the lxapp's rail item (§7.2) |
| Touch host in `regular` | The floating tab bar or the tab column (§8.3) |
| Phone (`compact`) | The bottom tab bar, at the platform's bar height: five slots, the fifth becoming **More** beyond five; a tablet's bar shows all declared tabs. An `immersive` bar on a phone is a centred capsule instead: its cells share the width down to the 56 minimum, then fewer show and **More**, a popover anchored to its cell, takes the rest; its bottom gap overlaps the system's gesture area, 8 clear of a gesture handle, but clears navigation buttons, which keep a scrim; the soft keyboard hides it |
| Inside an aside | A 28 pt row of page tabs under the navigation bar: icon and label, scrolling on overflow, a pop-up menu below 240 pt of width; the current tab in the selected colour over a 2 pt underline, without fill chips |

On a desktop only the active main lxapp's group is expanded; switching mains
collapses the others and reveals the incoming one. Expand and collapse are
instant; only the chevron animates. While collapsed, badges and red dots
aggregate onto the group header.

### 6.3 Two-level selection

- The lxapp's group header (or rail item) stays highlighted while the main
  shows that lxapp, whatever page it is on.
- A tab item is highlighted after a switch to its tab page. On a page that is
  not a tab page no item is selected.
- Tapping the selected tab does not navigate. On iOS it scrolls a WebView tab page's
  document to its top, at once under reduced motion; a GPU page does not scroll yet.
- A screen reader hears a tab's badge with its name. **More** speaks for its folded tabs:
  the selected one, then each badged one. A bare red dot is not announced yet: it has no
  SDK string.
- The two levels are visible at once and styled differently. The expanded rows
  carry a thin vertical attribution line on their left.

### 6.4 Colours

There are no colour keys. The bars take theme roles: `surface` for the
background, `text-muted` for unselected labels, `accent` for the selected label
and the desktop rows' left-edge bar, `line` for the divider and the attribution
line.

- **Touch hosts.** The bar sits on the lxapp's page and takes the roles of that
  page's theme (`theme_for(appid)`), in the page's appearance: it follows the
  page, never the system or the host on its own.
- **Immersive.** The page runs on under the bar, which is a material: the GPU
  View draws a floating pill in the page's `regular` glass, and under a strip blurs
  the page and tints it with the theme's `surface`; the host draws only the items. Its
  opacity is the framework's, never the lxapp's. As in the system's bar, a pill the size
  of the selected cell shades the glass (`text` at 12% in light, black at 24% in dark),
  the selected item takes `accent` and the others `text`. The bar keeps the page's
  appearance over any content. The glass is guarded so `text` keeps
  4.5:1 over any page. The one exception is the selected item's `accent`, which is not held:
  a light bar over a dark page would have to be nearly solid even for 3:1, and the pill marks
  the item too. The indicator moves between cells while the hit targets stay fixed.
  On Liquid, the cell bends the blurred page and catches light along its inner
  edge only while it moves; at rest it is flat. Glyphs stay sharp above it. The flat indicator remains
  visible on all tiers. Reduced motion places it immediately. Increasing text
  size raises the target cell width from 56 up to 96. The last visible cell opens **More** when
  needed. The list scrolls within the available height and reveals the active
  row on opening. Use actual cell positions for hits in either writing direction.
  With reduced transparency or high contrast, and on a WebView page, the
  bar is a solid plate in `surface`. iOS follows
  both settings live and Android its high-contrast text; HarmonyOS exposes neither to apps,
  so its GPU pages keep the glass.
- **Scrubbing.** While a finger slides the indicator, the cell under it takes the selected
  ink and weight. Navigation and the accessibility selection wait for the release, and a
  cancelled slide puts the ink back.
- **Desktop and inside an aside.** The rows are host chrome and take the host
  theme's roles.

An item's single `icon` is a template the host tints with these colours.
A raster icon keeps its own colours. An item whose icon is missing or fails to
load is its label alone, larger and centred in the cell; without a label, a
monogram from the page path.

---

## 7. Desktop shell

macOS and Windows, and a Runner desktop preset. The two platforms MUST match in
structure, spacing, selection and separation. System controls and background
materials follow the desktop platform.

### 7.1 Layout

```text
┌─────────┬──────────────────────────┬─────────┐
│ sidebar │        main area         │  aside  │
│  pins   │                          │  slots  │
│  mains  │      lxapp / browser     │         │
│         ├──────────────────────────┤         │
│ actions │       bottom aside       │         │
└─────────┴──────────────────────────┴─────────┘
```

The main and the slots share the content layer, above the sidebar's base
layer, with clear boundaries between regions. Floats sit above the content
layer, and dialogs above every surface (§1.5).

### 7.2 Sidebar and main switcher

The host owns the sidebar material. It never samples a page texture or changes
the page viewport when a peek opens. The docked sidebar and rail share a base.
macOS 26 uses regular glass for both modes and extends the main background
behind the dock. `LxAppPageExtension` draws that extension and passes every click to the
page. Older systems use sidebar and popover materials. Windows requests Mica for the dock
and the rail on Windows 11 build 22621 or later; peeks and rail menus there are solid. With a
host theme all of it is solid: Mica's grey would part the sidebar from the tinted ground. Only
the GDI background fill admits the system material. Keep the main window's non-client
frame unchanged. Unsupported systems and text hints use solid fills.
GDI fills and text leave alpha at 0, which Mica shows through: a child window drawn with
GDI over it must be opaque (`opaque_child::make_opaque`, or `fill_opaque` for a fill).

Inactive windows use the flat base; on macOS before 26 the system material draws its own
inactive look. On macOS a window is active while it is main, so a sheet or file panel that
takes key status leaves the material. Reduced transparency, increased
contrast, the product's own contrast preference included, and a host theme with `"glass": "solid"` disable the material; so does
energy saver on Windows, where the system drops it anyway.

The ground's own colour (`shell`, or `surface-overlay` for a rail menu) covers at least
60% of the material on every platform, 85% of the dark ones on macOS before 26, whose
grey would take the ground's hue, and more where the theme's text needs it
(`lingxia_theme::share_over`): over the material's worst case `text` keeps 4.5:1 and
`text-muted` 3:1, with 15% in hand, since the system blends in the display's own colour
space. Each SDK states that worst case for its own materials. Selection, focus and drop
targets remain native in every state.

macOS and Windows share structure, spacing rules, selection and separation;
their metrics are each platform's own:

| Metric | macOS (pt) | Windows (dp) |
|---|---:|---:|
| Expanded sidebar, default / user-resizable up to | 148 / 400 | 148 / 400 |
| Icon rail | 56 | 56 |
| Top-level row height / gap | 40 / 4 | 36 / 4 |
| Tab item row height; gap below header / between items | 34; 2 / 0 | 28; 1 / 0 |
| Close overlay on the selected item | 26 | 24 |
| Rail divider between pins and mains | 18, with 5 either side | 22 |
| Pin grid columns | 4 | 3 at the default width, 4 when wider |
| Rail page panel width | 188 | 220 |
| Footer action row height / outer inset | 34 / 6 | 30 / 8 |
| Demote drop band | 96, tinted while a group hovers | 72, not tinted |
| Aside default (left / right) / top or bottom | 320 / 320 | 380 / 280 |
| Aside maximum | until the main reaches its minimum (700 before the window is measured) | 700 |
| Float default size, minimum (`FloatSize`) | 360 × 420, 240 × 160 | 360 × 420, 240 × 160, 24 from the edges |

The sidebar budget (§4.1) reserves 220 whatever the sidebar's actual width.

**Switcher.**

- It lists mains only, in stable graph order, lxapp, web and native mains
  interleaved. Asides never appear in it. A main lxapp MUST NOT gain a tab strip
  inside its content rectangle.
- The runtime id is the only switcher identity. An appId, terminal session id, URL
  or browser workspace tab id is provider metadata.
- While mains exist, exactly one is selected. The root has no close action;
  replacing it is a host configuration matter, not a tab action.
- Each provider supplies its title, icon, capabilities and menu section; the
  shell applies user title overrides and appends lifecycle actions. Browser and
  terminal mains may offer close and rename when not the root. An lxapp's menu
  holds its More actions, not generic close and rename. Close Others / Close
  After follow switcher order and skip the root and items that cannot close.
- Browser workspace tabs are internal to one browser main: opening, navigating
  or closing one never adds, renames or removes a switcher item.
- Pins and sidebar actions stay fixed, outside the scrolling switcher.

**Rows.**

- Top-level rows keep one uniform gap between any two, measured on the visible
  background or hover outline. Changing row type adds no margin, band or
  separator. Larger text grows rows, never the gap.
- Tab item rows are tighter than top-level rows to show attribution, never
  small enough to mis-tap; after the last item the top-level gap returns.
- lxapp rows have a persistent chevron and a rounded app tile; web rows a
  slightly smaller bare favicon. No extra background grouping.
- Hovering the selected item replaces its icon with a rounded close button
  when, and only when, the item can close. Other icons stay; a click
  selects.
- On hover a workspace row shows a vertical ellipsis that opens the same menu
  as right-click. Row controls (ellipsis, close, disclosure) have a circular
  hover wash; menus follow the chrome's light or dark scheme.

**Icon rail.** The rail keeps the switcher's identities, order and gap, and
never shows an lxapp's tab bar in place of mains. With pins and mains both
present, a low-contrast divider sits in their gap. Every
icon-only item exposes its label as tooltip and accessibility text.

**Sidebar controls.** The collapse and expand toggles sit at the top, outside
the scroller. Windows centres a left sidebar's toggles in the caption row; a
right sidebar clears the caption buttons. macOS aligns them with the traffic
lights, and the rail adds a 32 pt row below them (without that clearance in a
frameless window). The collapse button is trailing-aligned with a 24 hit target
and an 18 glyph; the expand button is centred in the rail with rail item
metrics. Both show the hover wash. Switching modes never moves a toggle between
header and footer, and the footer reserves no toggle slot. Cmd/Ctrl+\ toggles
the sidebar.

**Peek.** Hovering the rail's expand control for 300 ms shows the expanded
sidebar as a shadowed overlay. The committed width, the workspace, docked
panels and reported metrics do not change, and the peek is never persisted. It
slides in (no motion under reduced motion). It stays while the pointer is inside
and closes 250 ms after it leaves, at once on Esc, a click outside or the window
losing key status, and before a size-class change or a pin. Choosing a
navigation target closes it; toggles, closing an item, a menu or rename keep it
open. It keeps the rail's header row, so the expand control stays under the
pointer. Clicking that control, or Cmd/Ctrl+\, pins the sidebar expanded. It
does not open from rail items, while a rail page panel shows, or while a button
is held, and opening it closes rail hover panels. In a `compact` window pinning
is unavailable: the control closes the peek and Cmd/Ctrl+\ toggles it.

**Demote band.** While a sidebar group is dragged, a band along the main
area's inline end (by the display language, as an `end` aside docks) is the drop target for demotion (§3.1). A drag keeps the plain arrow cursor and shows the element's name on a
translucent chip under the pointer — never a move or "not allowed" cursor.

### 7.3 Pins

- Pins are user state. There is no app API to pin or unpin, in JS or Rust.
- Pins sit above the switcher in a grid: at most eight, lxapp and web pins
  together. Tiles are 36 × 36 with a gap of 5, centred; an incomplete row stays
  aligned to the first slot. The grid never scrolls.
- Every path that pins — page menu, address bar, context menu, bookmark
  manager, lxapp menu — goes through one shared operation, which enforces the
  limit. Over it the operation reports the limit reached, with the maximum, and
  the host shows a localised message. A stored pin is never hidden by rendering.
- One ordered, mixed list is persisted. Hosts MUST NOT put lxapps before
  websites.
- An lxapp pin is a launch intent. Clicking it opens or selects that lxapp as a
  main, which has its own switcher row; removing the pin does not close it. When
  the lxapp is live as an aside, the click promotes it (§3.1); it does not
  inherit a declared aside role. Sidebar actions and `openDeclared` keep the
  declared role.
- A main opened from a pin occupies exactly the root main's rectangle: no inset,
  card, offset or tab strip of its own, and the previous main is hidden.
- A website pin opens or selects a main browser tab.

### 7.4 Sidebar actions on screen

The writer's declaration rules are in §11.6. Placement:

- **Header**: at most two icon-only actions, in declaration order. A bootstrap
  Settings entry takes the first slot when configured; runtime actions beyond
  the free slots are dropped in declaration order with one logged warning per
  distinct set. If the actions do not fit beside the window controls, none
  render; partial truncation by width is not allowed. In the rail, header
  actions lead the icon stack.
- **Footer, expanded**: rows 4 apart (row height and inset per platform,
  §7.2). An action without `value` is a square icon button one row high;
  buttons in a row are 2 apart. An
  action with `value` is a value cell: icon and value on one line,
  tail-truncated. Its minimum width is measured with native font metrics: the
  icon, the padding and the whole value, or two CJK characters and an ellipsis
  when the value is longer. Its icon sits on the buttons' column.
- Declaration order is visual order. Icon buttons wrap only when the next one
  does not fit. A value cell joins the buttons before it when its minimum fits,
  takes the rest of the row and ends it. When its minimum does not fit it starts
  the next row, except after a single icon button, which it keeps beside it and
  truncates further: one icon never stands alone above a value.

  ```text
  [a, B, c, d, E]   (capitals carry a value; c, d and E's minimum overflow)
  │ a │ B value…          │
  │ c │ d                 │
  │ E value…              │
  ```

- At most five footer rows show; beyond that the footer scrolls rather than
  squeezing the switcher. The shell does not reorder to keep value cells
  visible.
- Background is transparent; hover is a quiet wash with radius 6; a disabled
  action mutes icon and text and has no hover.
- **Footer, rail**: icon only, with the same scrolling and disabled treatment.
  The rail keeps room for the expand control; actions never overlap it.
- **Tooltip**: `label`, or `label`, the localised separator and `value`; a
  value equal to its label shows once. Expanded footer tooltips open above the
  action, centred and kept inside the window, after the system delay; the rail
  shows them beside. macOS sets the accessibility label to `label` and the value
  to `value`. Windows custom chrome carries both in the tooltip.
- A warning is logged when two icon-only footer actions share an icon.
- Actions do not render on touch hosts; their declarations still validate and
  reappear if the process returns to a desktop form.

### 7.5 Window chrome

- The top system region belongs to the shell. A browser main may put its
  address bar there; an lxapp's navigation bar lives inside the main content.
  Browser system pages use that host navigation bar (title from the page's
  `navigationBar`, Back), not an address bar.
- `window: { frameless: true }` affects the main window only. With the default
  `controls: shell` the shell draws a persistent control strip and its own drag
  region, whatever the main.
- `controls: content` lets the home page draw the window buttons and drag
  regions (`app-region: drag / no-drag`). The build then requires the home lxapp
  to be the only main, and the runtime refuses browser and guest mains. Only in
  this mode does the writer drive the window controls (minimize, maximize,
  close, state).
- A page opened as a window uses the platform's standard frame and none of the
  main window's chrome.
- The first launch sizes the main window to 1200 × 800, shrunk to 85 % of the
  work area on smaller screens, never below 480 × 480 unless the work area is
  smaller, and centred on the screen the user is on (Windows: the monitor under
  the cursor, at its DPI). `lingxia.yaml` has no field for it; a host that calls
  the platform's default-size API overrides the size, still fitted to the work
  area. Later launches restore the persisted frame (§12).

### 7.6 A `compact` desktop window

A narrow desktop window is still a desktop shell. The icon rail stays, the main
stays a workspace, and an lxapp's tabs stay in the rail's page panel rather than
moving to the bottom. A browser main keeps its top address bar: the field
flexes and secondary actions MAY move to an overflow menu, but browser chrome
never moves to the bottom or into the rail. Asides are full-screen overlays
over the main pane (§4.3). The sidebar expand control opens the peek instead of
expanding.

---

## 8. Touch host in `regular`

### 8.1 Which hosts

A mobile host whose smallest width is at least 600 — an open foldable or a
tablet, real or in a Runner device frame — in the `regular` size class. Because
the smallest width does not change with rotation, the projection never flips
when the device turns. Pins, sidebar actions and the expanded sidebar do not
render, and the main area carries no top-right capsule. `isMobile()` stays
true.

### 8.2 App rail

With one main there is no column. With several (another lxapp, a web tab), a
56 dp rail lists them and switches between them. It lists apps only: the
presented lxapp's tabs are in the touch tab bar, and asides are not mains.

### 8.3 Touch tab bar

The presented main lxapp's tabs never sit in a sidebar. They form the touch tab
bar, shown only on a tab page of that main, outside the sidebar budget.

- **Floating tab bar**, while the window is clearly portrait (H ≥ 1.2 × W)
  and the bar has at most five tabs: the phone capsule's pill (§6.2), its
  cells sharing the main region's width within 56–96 dp, 16 dp in from the
  main region's leading edge and above the system area, where a phone's bar
  would be. Five cells clear a fold's crease even beside the app
  rail. The page keeps clear of the strip the bar stands in (an immersive page
  runs under it and pads itself by it), and the strip takes the page
  background. The pill is a plate: labels never sit directly on the page. The
  soft keyboard hides it while it is up.
- **Tab column** otherwise: an 80 dp column at the screen's right edge, its
  cells low, where a holding hand reaches them. A near-square open foldable is
  held like a book, by its sides, so it takes the column too. The column keeps
  its edge in right-to-left languages. With a docked side panel it moves to the
  main's left edge, so the main's tabs stay on the main's outer side. The column
  is opaque: the page does not run under it, and an immersive bar takes the
  navigation-bar colour.

Android and the Runner draw these shapes; iOS and HarmonyOS follow, and meanwhile keep
the bottom strip on a large screen. On an iPad an `immersive` bar is a centred capsule at
the top of a regular window of at least 680 × 440 pt: 44 pt tall, icon and label side by
side, each cell as wide as the longest label needs within 72–176 pt, folding into **More**
when the window runs out. It stands in the navigation row when the page hides its
navigation bar and the capsule clears the width of the host's close controls on both
sides; otherwise it takes a row of its own below, since a shown bar centres its title
where the tabs would be. **More** opens below it.

### 8.4 Status band

While a side column (the tab column, the app rail or an expanded sidebar) is
visible, the status bar is one band in the sidebar colour (the host theme's
`shell`) with one contrasting tint, and the column and the content both start
below it; an immersive page does not bleed under it. A real status bar has one tint, and in `regular` its
clock sits over the column, so the navigation-bar colour cannot reach it.
Without a side column, as in all of `compact`, the active page's navigation-bar
colour extends under the status bar and an immersive page bleeds behind it.

### 8.5 Side panel

The side panel holds lxapp and URL asides. It docks at the right of the main
when the display's smallest width is at least 600, and shares the content area
with it through a divider instead of taking a requested width: half each by
default, each side at least the touch side panel minimum, the ratio persisted.
The divider shows a grip only where there is room to drag it. When the host
reports a vertical hinge, the divider sits on it. Where the panel cannot dock, or when
maximized, it covers the main. Collapsed, it leaves the edge handle of §5.4.
System Back collapses an overlaid side panel before it reaches the main. While
a page is in media full screen, the panel and the tab column hide. Promote and
demote are the menu items of §3.1.

### 8.6 Back and gestures

System Back and edge-swipe Back act on the topmost region (§5.6). There is no
keyboard Back and no keyboard shortcut for the side panel on a touch host.

---

## 9. Phone (`compact`)

Phones, folded foldables, tablet windows narrower than 600, and their Runner
device frames.

### 9.1 Main

The main is full screen. The active lxapp's tab bar is at the bottom, an
`immersive` one as a centred capsule (§6.2).
Sidebar, pins, rail and sidebar actions do not render; an app that needs quick
entries draws them itself. With more than one main, a drawer button showing
their count opens the switcher.

Android system Back handles overlays first, then the active lxapp's page
history and leave guard. At a guest root it dismisses that guest. At a start
page (initial, declared or chosen by `onLaunch`) or a reset root, Back backgrounds
the host task, preserving its session and process. At another root page of the
home lxapp, Back and Home return to its declared start page and params, or its
initial page if none is declared. Only an explicit root outcome
permits backgrounding. An empty stack, missing app, or failed navigation must
not leave the host. Navbar Back remains page navigation. Three-button Back
and the Android back gesture use the same dispatcher. This does not implement
predictive-back animations.

### 9.2 Asides

- An aside covers the main full screen. System Back and edge-swipe Back hide the
  whole active slot and restore the main; its tabs are kept.
- lxapp and native slots MAY offer a header Back that does the same. A URL aside
  MUST NOT add one: browser chrome owns navigation and dismissal.
- For an lxapp or native slot, the header close closes the current child;
  closing the last closes the slot.

### 9.3 Browser chrome

- A URL main uses an editable address row above an action row: Back, Forward,
  Reload, New Tab, the tab switcher with its count, and Dismiss when an lxapp
  main can be restored. The desktop address bar and sidebar MUST NOT show behind
  or beside it.
- A URL aside uses one bottom row: Back, Forward, Refresh, the aside tab
  switcher with its count, and Dismiss. It has no address row, no New Tab, no
  overflow menu and no top-left Back. Its Back and Forward buttons move through
  page history; system Back, edge-swipe Back and Dismiss leave the whole slot
  even when history exists, keeping its tabs.
- A browser-only Runner uses the main's two rows without Dismiss, since no lxapp
  main is covered. Its field accepts URLs, not searches.
- Main tabs and aside tabs are separate groups: counts, switchers, activation and
  the successor chosen on close never mix them. A tab is closed from its own
  group's switcher; closing the last hides that group, and hiding or dismissing a
  group closes none of its tabs.

### 9.4 Floats and windows

Floats are bottom sheets; a platform with a native popover MAY use one.
`lx.nav.open({ page }, { placement: 'window' })` fails with `E_NOT_SUPPORTED` and
`placementUnsupported`; `['window', 'float']` falls back to a float.

---

## 10. `lingxia.yaml`

### 10.1 Declarations

A surface entry starts with its content key:

```yaml
surfaces:
  - lxapp: home
    role: main
    launch: true

  - lxapp: assistant
    role: aside
    edge: end
    size:
      width: 320

  - native: terminal
    role: aside
    edge: bottom
    platforms: [macos, windows]

  - lxapp: quick-panel
    role: float
    tray:
      icon: icons/tray.svg
```

There is at most one declaration per declaration id. Declarations give
build-time availability, provider choice and runtime defaults; they are not a
registration gate for dynamic lxapps, pages or URLs. A native provider is
reachable only through its declaration. `lingxia build` compiles declarations
into the generated `ui.json`.

### 10.2 Valid combinations

| Content | Roles in YAML | Runtime placements |
|---|---|---|
| lxapp | main, aside, float | main, aside, float |
| page | float | float, window |
| URL | main (macOS and Windows only) | main, aside |
| native | main, aside | main, aside |

The build checks:

- `edge` only on an aside, one of `start`, `end`, `top`, `bottom`; `start` and
  `end` follow the display language's direction; the default edge is `end`, and
  a native capability may set another default;
- `launch` only on a main, on at most one;
- a float declaration has a `tray:`; runtime floats need none; at most one tray
  surface per host;
- page declarations belong to the home lxapp, and a declared page has the stable
  key `declared:<page-name>` so tray and sidebar reopens reach the same instance;
- a `platforms` filter that excludes the current platform removes the surface
  and everything that refers to it;
- a URL surface requires the browser capability; a native surface is `terminal`
  or `browser` and requires its capability;
- a host declares exactly one main, or none and only tray floats; further mains
  are runtime workspaces;
- `controls: content` meets the single-main rule of §7.5.

There is no `sidebar:` field. Sidebar entries come only from
`lx.control.sidebarActions`.

---

## 11. Runtime API

### 11.1 Calls

"Control app" marks calls only the home lxapp may make; others get
`E_PERMISSION_DENIED`. The namespace is not the privilege.

| Call | Who | Does | Fails with |
|---|---|---|---|
| `lx.nav.open({ page, params? }, { placement, … })` | any lxapp | Its own page as a float or window; returns the handle at once, `opened` settles when shown | `E_INVALID_ARG`, `E_NOT_FOUND`, `E_NOT_SUPPORTED` (`placementUnsupported`), `E_INVALID_STATE` (`appClosed`) |
| `lx.nav.go({ url })` | any lxapp | A browser tab in main; settles when shown | `E_INVALID_ARG`, `E_PERMISSION_DENIED` (domain), `E_INTERNAL` |
| `lx.nav.open({ url }, { placement?, edge?, key?, size? })` | any lxapp | A browser tab in main (default) or the side panel; returns its handle at once | as `go({ url })` |
| `lx.nav.open({ app, page?, params? }, { placement: 'sheet', … })` | any lxapp | Another lxapp as a bottom sheet; returns its `AppSurface` at once | `E_INVALID_ARG`, `E_PERMISSION_DENIED`, `E_INVALID_STATE` (+ `appOpenInOtherRole`) |
| `lx.nav.go({ declared })` | Control app; any lxapp for a declaration with `guests: true` | Shows the declaration in its declared role; no handle | `E_NOT_FOUND`, `E_PERMISSION_DENIED` (`notControlApp`) |
| `lx.control.workspace.open({ app, page?, params?, channel?, version? }, { placement })` | Control app | Opens, focuses or moves another lxapp in main or aside | `E_INVALID_ARG`, `E_PERMISSION_DENIED` (+ `appUnderMaintenance` / `appSuspended`), `E_INVALID_STATE` (+ `rootSurfaceLocked` / `appOpenInOtherRole`) |
| `lx.control.workspace.openDeclared(id, options?)` | Control app | Opens a declaration with its own placement, or a keyed instance or another role | `E_NOT_FOUND`, `E_PERMISSION_DENIED`, `E_INVALID_STATE` (+ `rootSurfaceLocked`), `E_NOT_SUPPORTED` |
| `lx.control.terminal.open(options?)` | Control app | The terminal declaration, keyed per workspace; returns its handle at once | as `openDeclared`, on `opened` |
| `lx.nav.surface(key)` | any lxapp | Its own live page or URL tab by key | — |
| `lx.control.workspace.get({ app })` | Control app | The live lxapp's handle | — |
| `lx.control.workspace.get({ declared, key? })` | Control app | The live declaration's handle | — |
| `lx.control.workspace.list()` / `move(id, { to })` | Control app | The live surfaces; move an lxapp between main and aside | `E_INVALID_ARG`, `E_INVALID_STATE` (+ `rootSurfaceLocked`) |
| `lx.control.workspace.collapse(slot?)` / `restore(slot?)` | Control app | Collapse or show the `panel` (default) or `native` aside slot | `E_INVALID_ARG` |
| `lx.control.activate()` | Control app | Brings the product window forward without navigating | — |
| `lx.control.sidebarActions.replace / update / remove` | Control app | §11.6 | `E_INVALID_ARG`, `E_NOT_FOUND` |
| `lx.control.appDisplay.update(patch)` | Control app | The name and icon the shell shows for the app | `E_INVALID_ARG` |
| `lx.nav.go({ app, page?, params?, channel?, version? })` without options | any lxapp | App navigation inside the current surface (§11.3) | `E_INVALID_STATE` (+ `appOpenInOtherRole`) |
| `lx.nav.leaveApp()` | any lxapp | Back to the lxapp that opened this one | `E_INTERNAL` |
| `lx.app.tabBar.update(patch)` | any lxapp | Its own tab bar (§6.1) | `E_INVALID_ARG`, `E_INVALID_STATE` (`tabBarNotDeclared`) |

Process-level capabilities — update, exit, badge, autostart, tray,
notifications — are on `lx.host`, never on `lx.control`.

### 11.2 Opening

- `openDeclared(id)` without a `key` addresses the declaration's default instance. A
  non-empty `key` (1 to 128 UTF-8 bytes) selects or creates an additional
  instance where the provider admits several (the terminal does). Omitting `placement`
  uses the declared role; a `placement` focuses or moves the same instance (§3).
  `lx.control.terminal.open({ key: 'project-a', placement: 'aside' })` is a separate
  terminal workspace in the native slot that may later move to main without
  losing its PTYs. A declaration that shows an lxapp resolves to that app's
  `AppSurface`.
- On Android and HarmonyOS a `panels` declaration of lxapp content opens as an aside: the
  native side has the runtime add the graph node and open the lxapp as that panel, and
  Android hosts it in the side panel. A native declaration or another role answers
  `E_NOT_SUPPORTED` there.
- `lx.control.workspace.open({ app }, { placement })` creates, focuses or moves a dynamic lxapp; it needs no
  declaration. `placement` is `main` or `aside` and required; `lx.nav.go({ app })` is
  app navigation (§11.3). A float lxapp is declared and opened with `openDeclared`, so
  its tray anchor, dismissal and presentation exist. The target's `page` is a configured page
  name; full routes are rejected. `channel` defaults to `release`; `version`
  installs a newer version first and refuses an older one. `edge` is valid only
  with an aside and is a preference for layouts with room. Its `start` and `end`
  resolve to a physical side by the display language's direction when the call
  arrives (`end`, the default, is the left in a right-to-left language).
- A page takes `placement: 'float'`, `'window'`, or an ordered list of both, where the
  first the host can realize wins and the handle's `placement` says which. A page's
  surface options (`key`, `size`, `position`, `chrome`, `interaction`) need a `placement`,
  and `replace` / `reuse` refuse one: a placed page is not on the main stack.
  A URL takes `placement: 'main'` (the default) or `'aside'`.
- A float without a size hint takes its host's default (§7.2); it is centred,
  non-modal and dismissed by a tap outside, and in `compact` it is a bottom
  sheet whatever its position. A window defaults to 960 × 720 dp/pt, clamped
  to the work area. Sizes are hints, clamped by
  admission (§4.3); a non-finite, negative or malformed size fails with
  `E_INVALID_ARG`, while too little room degrades instead of failing. On a touch host,
  a float is placed again from its original hints when its window changes size.
- `interaction.closeButton` adds the standard circular close control over the content.
  On a touch host a plugin page's drawer that native code opens
  leaves 56 dp/pt beside it, measured on the narrower side of the screen. On iOS, which has no
  Back, so does every float of full height at a side that only a tap outside closes. A float
  with `dismiss: 'none'` needs it or its own close path. A modal float blocks
  input to what it covers (§5.5) and restores focus on close.
- An explicit `placement` changes only the live instance, never the declaration or the
  role later opens default to.
- URLs are `https:` or a host-authorized `file:`, and their domain must pass the
  lxapp's security policy; any other scheme fails with `E_INVALID_ARG`. The
  Control app opens the browser's pages with
  `lx.control.workspace.open({ app: 'app.lingxia.browser', page }, { placement })`. Host-wide Settings is
  native chrome, never a Logic destination. Handing a URL to the system still
  passes the host's scheme allowlist.

### 11.3 App navigation and App Surfaces

| Operation | Changes | Switcher | Back | Returns |
|---|---|---|---|---|
| `lx.nav.go({ app, … })` | Pushes an app onto the current lxapp surface's app stack | Keeps the current item | `lx.nav.leaveApp()` pops to the previous app | `Promise<void>` |
| `lx.control.workspace.open({ app }, { placement: 'main' })` | Creates or focuses a dynamic lxapp surface | Its own item | Closing destroys the surface and its app stack | `AppSurface` |
| `openDeclared(id, { placement: 'main' })` on an lxapp declaration | Creates or focuses that declared surface | Its own item | Closing destroys it; reopening uses the declaration | The app's `AppSurface` |

A surface opened as main is a parallel workspace with its own runtime id, item,
role and handle. App navigation is sequential inside the selected surface and
never creates or moves a shell item; the app on top of the stack changes, the
surface does not. Navigating to the lxapp already running is a no-op.
Navigating to an lxapp docked as an aside fails with `E_INVALID_STATE` (`appOpenInOtherRole`) rather
than moving or cloning it.

### 11.4 Handles and messaging

- A handle is bound to its surface for life and reports `kind`, the live
  `placement` (updated when the surface moves or the user drags it),
  `visible` (a `Live<boolean>`) and `alive`, with `show`, `hide`, `close`,
  `opened` (settles once shown) and `closed` (settles once with `{ reason }`, a
  `CloseReason`: `user`, `api`, `opener`, `replaced`, `reclaimed`, `appClosed`, …).
  A sheet has no `show` / `hide` / `focus`; they reject `E_NOT_SUPPORTED`.
- One live lxapp has one handle, an `AppSurface`: `lx.control.workspace.open({ app }, { placement })`,
  `workspace.get({ app })` and the `openDeclared` / `get({ declared })` of the declaration that shows it return
  the same object. A declaration whose lxapp is not live returns `undefined`
  from `get({ declared })`.
- A URL handle covers one tab (`scope: 'tab'`, with `activate()`, `close()` and `closed`),
  or, when the host does not name the tab, the browser's tab group
  (`scope: 'group'`), whose lifetime the shell owns: it has no `close`, `closed` or `activate`. A builtin page's handle
  reports identity only.
- Page surfaces have instance-bound messaging: messages address one instance,
  never broadcast by appId or page name, and replies return to the opener's
  handle. A native surface has messaging only when its capability declares it.
- Automation reads each runtime id's owner from `surfaceLayout().identities`.

### 11.5 Shell writer

- On a host with Logic, the Control app is the writer, through `lx.control` and
  the composition calls of `lx.control.workspace`. Host Rust does not write the same state
  in parallel.
- On a host without Logic, host Rust is the writer through an equivalent
  `lingxia` facade with the same states and errors.
- The writer declares sidebar actions (§11.6); sets the name and icon the shell
  shows for its app (`appDisplay.update`: a name of 1 to 64 characters, an icon
  of at most 1 MiB and 4096 px a side, ranked above the registry and
  `lxapp.json`, kept per service environment); and, under `controls: content`,
  drives the window controls.
- Where they do not render (touch hosts), writer declarations still validate.

### 11.6 Sidebar actions

A sidebar action is a stateless command in the header or footer. The shell runs
its callback and owns no target behaviour; it is not the sidebar and needs no
declared surface.

- Each action has a stable `id` (non-empty, unique across both placements),
  `placement` (`header` or `footer`), `label`, `icon` and `onSelect`, and may be
  `disabled`. A footer action may carry a `value`: the changing fact it shows,
  such as the working brand, store or account. Its presence is the only signal;
  empty means absent.
- `label` is the tooltip and accessibility name and is never drawn.
- `icon` is a bundled path or an `lx://temp`, `lx://usercache` or `lx://userdata`
  file, resolved through the lxapp's sandboxed resource resolver before the
  host sees it. Native absolute paths, `file:` and network URLs, and parent
  traversal are rejected. An SVG is a template the host draws in the shell's
  muted text colour, dimmed while disabled. A raster PNG, JPEG or WebP keeps its
  colours and is centre-cropped to the square slot. Icon-only actions are told
  apart by their icon alone.
- `replace` sets the whole generation atomically: the shell validates it all
  before touching handlers or chrome, and a refused generation leaves the
  previous one showing. It is refused with `E_INVALID_ARG` for a duplicate or
  empty id, a third header action, a header `value`, or a third footer value;
  the message names the ids. `replace([])` clears.
- `update(id, patch)` changes icon, label, value or disabled state, validated
  against the whole patched generation. A present `value` of `undefined`, `null`
  or `''` clears it. An empty patch or unknown field is `E_INVALID_ARG`; an
  unknown id is `E_NOT_FOUND`. `remove(id)` drops one action and its callback.
- All three commit at call time, in call order, and return a promise that
  rejects rather than throws.
- Callbacks are generation-scoped: replacing or removing an action unregisters
  its callback. Actions do not outlive the process, so the writer declares them
  on every Logic launch; the shell never shows entries whose callbacks do not
  exist yet. Within a process an explicit empty generation differs from "no
  writer yet".
- Activation by mouse, keyboard, accessibility, shortcut or automation is one
  semantic and runs the callback once. A disabled action is visible and cannot
  activate. Actions are never selected; whatever the callback opens owns its own
  state.
- Apps control no layout: no weight, colour, size or row. Hover and disabled
  styling are the shell's.
- A callback opens content explicitly: `lx.control.workspace.openDeclared(id)`,
  `lx.control.workspace.open({ app }, options)` or `lx.nav.go({ app })`. Hosts never infer a target, open an lxapp, toggle a
  provider or draw a fallback glyph.

### 11.7 Shell routes for trusted pages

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

## 12. Persistence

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

## 13. Naming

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
| dock region | `can_dock` | `canDock` | docked |
| role moves | `promote / demote` | — | — |
| sidebar | `sidebar` | — | tabbar (the lxapp's), rail (the collapsed form) |
| main switcher | `switcher` | — | — |
| touch tab bar | `touch_tab_bar`; shapes `floating`, `tab_rail` (the tab column) | — | sidebar |
| tab capsule | `capsule` (a phone's `immersive` bottom bar) | — | pill, island |
| sidebar action | `sidebar_action` | `lx.control.sidebarActions`, `SidebarAction` | activator, launcher |
| pin | `pin` | — | favorite, shortcut |
| size class | `size_class` | `sizeClass` (`compact` \| `regular`) | medium, expanded, breakpoint |
| hinge | `hinge` | `env.hinge` | fold |
| host form | `host_class` | `isMobile()` / `isDesktop()` | pad as a third class |
| tablet | `pad` | — | tablet host class |
| admission | `admission` | — | — |
| errors | `E_*` | verbatim | per-platform names |
