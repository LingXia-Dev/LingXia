# Adaptive layout

## 1. Size class and the layout decision

One procedure turns a window into a layout. See [desktop shell](desktop-shell.md), §4
and §5 for how each host draws the result.

### 1.1 Constants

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
than its host's maximum ([desktop-shell §1.2](desktop-shell.md)).

### 1.2 Inputs

- **W**, the available width: the main window's client area on a desktop, the
  app window on a touch host, the simulated screen in a Runner device frame.
- **H**, its height.
- **Smallest width** of the display ([surfaces §1.2](surfaces.md)).
- **Host form**: desktop or mobile.
- **Mains**: how many there are, including web tabs and pins on a desktop.
- **Asides**: each slot's edge, requested width, and whether it is collapsed.
- **Sidebar preference**: whether the user collapsed the desktop sidebar.
- **Tab bar**: whether the presented main is on a tab page, and how many tabs it
  shows.
- **Hinge**: position, orientation and posture, when one crosses the window.

### 1.3 Procedure

1. **Size class.** `regular` when W ≥ 600, else `compact`. A `regular`
   window stays so until W < 576; the hysteresis lies below 600 only, since
   600 is the full width of many tablets. The first measurement decides
   alone. Until it a page is `compact`; the shell is laid out as `regular`,
   so what a launch docks is not first shown as an overlay.
2. **Host kind.**
   - Desktop host form: the desktop shell ([desktop-shell §1](desktop-shell.md)), in either size class.
   - Mobile host form with smallest width ≥ 600 and size class `regular`: the
     touch host in `regular` (§4).
   - Any other mobile host: the phone projection (§5). A phone stays here when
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
   splits the content area instead (§4.5). When the user explicitly opens an aside that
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
6. **Tab bar shape** (§3.2). On a touch host in `regular`: the floating tab bar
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

### 1.4 Worked examples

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

## 2. Asides and the side panel

These rules apply to every docked [slot](surfaces.md). See §2.6 for placement.

### 2.1 The strip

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
  sidebar promotes it, [surfaces §3.1](surfaces.md)). Under pressure tabs drop their text, then the
  strip scrolls; tabs never shrink to slivers.
- The strip has no create entries and no strip-level menu: no "+", no strip
  "···". Content enters a slot through the open API, sidebar actions or the
  sidebar's browser "+".

### 2.2 The tab menu

Each tab has one menu, reached by its "···" button (space always reserved;
shown on hover, always on a one-child header) and by right-click. In order:
the content's identity header; **Open in Main Area** ([surfaces §3.1](surfaces.md));
the content's own section (a URL tab's page actions — bookmark, pin, copy link,
open externally; an lxapp's More actions); **Close**. Collapse and maximize
are strip controls and stay out of the menu.

### 2.3 Collapse, overlay and maximize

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

### 2.4 Content inside a slot

- An lxapp aside shows its page navigation bar below the strip only while Back
  or Home has somewhere to go. At the root of its stack the bar takes no height
  unless Home is offered (a landing page that is neither initial nor a tab);
  `navigationBar: 'none'` never shows it. Page titles never move into the
  strip.
- An lxapp with a tab bar can always be an aside. On its tab pages the
  framework draws the tab bar as a 28 pt row of page tabs under the navigation
  bar (§3.2).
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

### 2.5 Keys and Back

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
  overlaid slot is dismissed whole (§5.2) before the main's stack pops. In a float they go to its
  page. An open dialog, back handler or leave guard takes them, else the float closes.
  A cover asks only its page's back handler and
  stays; Back then backgrounds the host, and the edge swipe of iOS does nothing.

### 2.6 Where each host puts the slots

| | Desktop | Touch host in `regular` | `compact` |
|---|---|---|---|
| Side panel | Docked at its edge; user-resizable | Docked at the right, sharing the content area through a divider (§4.5) | Full screen over the main |
| Native slot | Docked at its edge | As the side panel | Full screen over the main |
| No room to dock | Over the main pane | Over the main pane | — |
| Collapsed or dismissed | Edge handle | Edge handle | Edge handle |

---

## 3. The lxapp tab bar

### 3.1 One model

An lxapp declares two to ten tabs in `lxapp.json` `tabBar`, each with a page,
label and icon. Every host shows the same items, selection, badges and red
dots. `lx.app.tabBar.update` patches items, badges and visibility. The bar has
no colour configuration: its colours are theme roles (§3.4), and a `style`
field is rejected (`E_INVALID_ARG`). An lxapp without a tab bar gets `E_INVALID_STATE` with
`tabBarNotDeclared`.

- `visibility: 'hidden'` hides the bar wherever it is projected; on a desktop
  it hides the expanded rows and disables the chevron. `'auto'` clears that and
  expands. The user's chevron toggles a separate user collapse and never
  overrides an API hide.
- The bar shows only while the presented main is on a tab page. A non-tab page
  hides it on touch hosts; on the desktop the rows stay expanded and no item is
  selected (§3.3), because the sidebar is a persistent navigation region.
- A tab without `label` is never a blank cell or an empty menu row: macOS shows
  the icon alone, named from its page path for tooltip, accessibility and
  pop-up; Windows, whose rows are text only, shows the page's title, else its
  page name.

### 3.2 Projections

The host grows a bottom bar by the system area below it, including home
indicators, navigation buttons and gesture zones. A phone's immersive
capsule overlaps that area as described below. The soft keyboard hides a
bottom capsule even with explicit visibility. Remove its shape and reservation
together. On iOS the capsule sits inside a full-width strip. A simulated
phone in the Runner still uses a strip for immersive tabs.

| Host | Where the tabs go |
|---|---|
| Desktop, expanded sidebar | Child rows under the lxapp's group header ([desktop-shell §1.2](desktop-shell.md)) |
| Desktop, icon rail | A page panel that floats out from the lxapp's rail item ([desktop-shell §1.2](desktop-shell.md)) |
| Touch host in `regular` | The floating tab bar or the tab column (§4.3) |
| Phone (`compact`) | The bottom tab bar, at the platform's bar height: five slots, the fifth becoming **More** beyond five; a tablet's bar shows all declared tabs. An `immersive` bar on a phone is a centred capsule instead: its cells share the width down to the 56 minimum, then fewer show and **More**, a popover anchored to its cell, takes the rest; its bottom gap overlaps the system's gesture area, 8 clear of a gesture handle, but clears navigation buttons, which keep a scrim; the soft keyboard hides it |
| Inside an aside | A 28 pt row of page tabs under the navigation bar: icon and label, scrolling on overflow, a pop-up menu below 240 pt of width; the current tab in the selected colour over a 2 pt underline, without fill chips |

On a desktop only the active main lxapp's group is expanded; switching mains
collapses the others and reveals the incoming one. Expand and collapse are
instant; only the chevron animates. While collapsed, badges and red dots
aggregate onto the group header.

### 3.3 Two-level selection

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

### 3.4 Colours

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

## 4. Touch host in `regular`

### 4.1 Which hosts

A mobile host whose smallest width is at least 600 — an open foldable or a
tablet, real or in a Runner device frame — in the `regular` size class. Because
the smallest width does not change with rotation, the projection never flips
when the device turns. Pins, sidebar actions and the expanded sidebar do not
render, and the main area carries no top-right capsule. `isMobile()` stays
true.

### 4.2 App rail

With one main there is no column. With several (another lxapp, a web tab), a
56 dp rail lists them and switches between them. It lists apps only: the
presented lxapp's tabs are in the touch tab bar, and asides are not mains.

### 4.3 Touch tab bar

The presented main lxapp's tabs never sit in a sidebar. They form the touch tab
bar, shown only on a tab page of that main, outside the sidebar budget.

- **Floating tab bar**, while the window is clearly portrait (H ≥ 1.2 × W)
  and the bar has at most five tabs: the phone capsule's pill (§3.2), its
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
where the tabs would be. **More** opens below it. This top placement applies outside sheets.
GPU pages receive the top overlap and exact capsule shape. WebViews start
below it with no bottom reservation. Compact iPad windows use the bottom capsule.

### 4.4 Status band

While a side column (the tab column, the app rail or an expanded sidebar) is
visible, the status bar is one band in the sidebar colour (the host theme's
`shell`) with one contrasting tint, and the column and the content both start
below it; an immersive page does not bleed under it. A real status bar has one tint, and in `regular` its
clock sits over the column, so the navigation-bar colour cannot reach it.
Without a side column, as in all of `compact`, the active page's navigation-bar
colour extends under the status bar and an immersive page bleeds behind it.

### 4.5 Side panel

The side panel holds lxapp and URL asides. It docks at the right of the main
when the display's smallest width is at least 600, and shares the content area
with it through a divider instead of taking a requested width: half each by
default, each side at least the touch side panel minimum, the ratio persisted.
The divider shows a grip only where there is room to drag it. When the host
reports a vertical hinge, the divider sits on it. Where the panel cannot dock, or when
maximized, it covers the main. Collapsed, it leaves the edge handle of §2.3.
System Back collapses an overlaid side panel before it reaches the main. While
a page is in media full screen, the panel and the tab column hide. Promote and
demote are the menu items of [surfaces §3.1](surfaces.md).

### 4.6 Back and gestures

System Back and edge-swipe Back act on the topmost region (§2.5). There is no
keyboard Back and no keyboard shortcut for the side panel on a touch host.

---

## 5. Phone (`compact`)

Phones, folded foldables, tablet windows narrower than 600, and their Runner
device frames.

### 5.1 Main

The main is full screen. The active lxapp's tab bar is at the bottom, an
`immersive` one as a centred capsule (§3.2).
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

### 5.2 Asides

- An aside covers the main full screen. System Back and edge-swipe Back hide the
  whole active slot and restore the main; its tabs are kept.
- lxapp and native slots MAY offer a header Back that does the same. A URL aside
  MUST NOT add one: browser chrome owns navigation and dismissal.
- For an lxapp or native slot, the header close closes the current child;
  closing the last closes the slot.

### 5.3 Browser chrome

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

### 5.4 Floats and windows

Floats are bottom sheets; a platform with a native popover MAY use one.
`lx.nav.open({ page }, { placement: 'window' })` fails with `E_NOT_SUPPORTED` and
`placementUnsupported`; `['window', 'float']` falls back to a float.

---

## 6. Naming

Code uses these roots; only the case changes between languages (Rust
`snake_case`, TS `camelCase`, YAML lowercase). Synonyms are not used.

| Term | Root | TS / JS | Not |
|---|---|---|---|
| dock region | `can_dock` | `canDock` | docked |
| touch tab bar | `touch_tab_bar`; shapes `floating`, `tab_rail` (the tab column) | — | sidebar |
| tab capsule | `capsule` (a phone's `immersive` bottom bar) | — | pill, island |
| size class | `size_class` | `sizeClass` (`compact` \| `regular`) | medium, expanded, breakpoint |
| hinge | `hinge` | `env.hinge` | fold |
| host form | `host_class` | `isMobile()` / `isDesktop()` | pad as a third class |
| tablet | `pad` | — | tablet host class |
| admission | `admission` | — | — |
