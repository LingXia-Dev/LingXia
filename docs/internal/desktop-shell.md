# Desktop shell

## 1. Desktop projection

macOS and Windows, and a Runner desktop preset. The two platforms MUST match in
structure, spacing, selection and separation. System controls and background
materials follow the desktop platform.

### 1.1 Layout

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
layer, and dialogs above every surface ([surfaces §1.5](surfaces.md)).

### 1.2 Sidebar and main switcher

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

The sidebar budget ([adaptive-layout §1.1](adaptive-layout.md)) reserves 220 whatever the sidebar's actual width.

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
area's inline end (by the display language, as an `end` aside docks) is the drop target for demotion ([surfaces §3.1](surfaces.md)). A drag keeps the plain arrow cursor and shows the element's name on a
translucent chip under the pointer — never a move or "not allowed" cursor.

### 1.3 Pins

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
  the lxapp is live as an aside, the click promotes it ([surfaces §3.1](surfaces.md)); it does not
  inherit a declared aside role. Sidebar actions and `openDeclared` keep the
  declared role.
- A main opened from a pin occupies exactly the root main's rectangle: no inset,
  card, offset or tab strip of its own, and the previous main is hidden.
- A website pin opens or selects a main browser tab.

### 1.4 Sidebar actions on screen

The writer's declaration rules are in [surfaces §5.6](surfaces.md). Placement:

- **Header**: at most two icon-only actions, in declaration order. A bootstrap
  Settings entry takes the first slot when configured; runtime actions beyond
  the free slots are dropped in declaration order with one logged warning per
  distinct set. If the actions do not fit beside the window controls, none
  render; partial truncation by width is not allowed. In the rail, header
  actions lead the icon stack.
- **Footer, expanded**: rows 4 apart (row height and inset per platform,
  §1.2). An action without `value` is a square icon button one row high;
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

### 1.5 Window chrome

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
  area. Later launches restore the persisted frame ([surfaces §6](surfaces.md)).

### 1.6 A `compact` desktop window

A narrow desktop window is still a desktop shell. The icon rail stays, the main
stays a workspace, and an lxapp's tabs stay in the rail's page panel rather than
moving to the bottom. A browser main keeps its top address bar: the field
flexes and secondary actions MAY move to an overflow menu, but browser chrome
never moves to the bottom or into the rail. Asides are full-screen overlays
over the main pane ([adaptive-layout §1.3](adaptive-layout.md)). The sidebar expand control opens the peek instead of
expanding.

---

## 2. Naming

Code uses these roots; only the case changes between languages (Rust
`snake_case`, TS `camelCase`, YAML lowercase). Synonyms are not used.

| Term | Root | TS / JS | Not |
|---|---|---|---|
| sidebar | `sidebar` | — | tabbar (the lxapp's), rail (the collapsed form) |
| main switcher | `switcher` | — | — |
| sidebar action | `sidebar_action` | `lx.control.sidebarActions`, `SidebarAction` | activator, launcher |
| pin | `pin` | — | favorite, shortcut |
