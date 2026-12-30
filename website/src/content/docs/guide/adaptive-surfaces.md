---
title: Adaptive surfaces
description: Declare host surfaces once, let LingXia realize them for the available screen, and adapt each page to the room it has.
sidebar:
  order: 9
---

A native host describes its UI as a flat `surfaces:` list in `lingxia.yaml`. You declare the content and its relationship to the main experience; the host realizes it as a window, tab, docked panel, full-screen overlay or tray popover according to the available size.

## Content keys and roles

Every entry has exactly one content key. Its value is also the surface identity; there is no separate `id` field.

| Content key | What it opens | Roles |
|---|---|---|
| `lxapp` | An lxapp by `appId` (optionally a `page` and `query`) | `main`, `aside`, `float` |
| `url` | An in-app browser page (requires `capabilities.browser`) | `main` on macOS and Windows only. On any platform, open a browser aside at runtime with `lx.nav.open({ url }, { placement: 'aside' })`. |
| `native` | `terminal` or `browser`, macOS/Windows | `terminal`: `main` or `aside`; `browser`: `main` |

Roles describe relationships, not platform widgets:

- `main` is the top-level destination. At most one `main` sets `launch: true`.
- `aside` assists the current main. `edge` and `size` are placement hints.
- `float` is a tray-anchored popover and therefore requires `tray:`.

## A valid declaration

```yaml
capabilities:
  browser: true
  terminal: true

surfaces:
  - lxapp: my-home
    role: main
    launch: true
    tray:
      icon: icons/tray.svg
      label: My App
      action: activate

  - lxapp: assistant
    role: aside
    edge: end
    size: { width: 320 }

  - native: terminal
    role: aside
    edge: bottom
    platforms: [macos, windows]
```

Each lxapp must also be listed in `resources.bundles`, unless it is provided at runtime. `lingxia build` validates this list and generates the runtime configuration; never edit the generated files.

There is no `sidebar:` field. The [Control app](../control-app/) sets the desktop sidebar's action rows at runtime with `lx.control.sidebarActions.replace([...])` on every launch, and its name and icon with `lx.control.appDisplay.update(...)`. Pins belong to the user and are not writable by app code.

At the shell level the same declaration drives several realizations:

- **Wide desktop** — full sidebar and docked asides beside the main.
- **Medium desktop** — the sidebar collapses to an icon rail; at most one aside stays docked.
- **Narrow desktop** — the icon rail remains; asides overlay the main when they cannot dock.
- **Tablet or open foldable** — no sidebar: tabs sit in a floating bar or an edge column, and an aside docks beside the main in a side panel, half each by default and split at the hinge.
- **Phone** — `main` goes full screen with a bottom tab bar, and an aside opens over it.

## Size classes

Every page of an lxapp reads the same size class, taken from the lxapp's content area:

| `sizeClass` | Content width |
|---|---:|
| `compact` | less than 600 logical pixels |
| `regular` | 600 and above |

Near 600 it switches with 24 pixels of hysteresis (compact holds until 624, regular until below 576), so a resize at the edge does not flicker. It comes from the lxapp's content area, not the window or the device: an aside in a wide desktop window may still be `compact`. `regular` means room, not desktop — an unfolded foldable, a tablet and a desktop workspace are all `regular`. Do not branch on the device for layout.

In a GPU View, read it from `useEnv()` and change the layout; the page re-renders in place, keeping `data` and local state:

```tsx
export function render({ data }: View) {
  const env = useEnv();
  const regular = env.sizeClass === 'regular';
  return (
    <page className="p-4">
      <view className={regular ? 'grid grid-cols-[18rem_1fr] gap-6' : 'gap-4'}>
        <OrderList orders={data.orders} />
        {regular ? <OrderDetail order={data.selected} /> : null}
      </view>
    </page>
  );
}
```

- The `regular:` class variant (`grid-cols-1 regular:grid-cols-2`, `regular:hidden`) does the same in a class.
- Liuli's `ListDetail` (drills into the detail on `compact`, side by side on `regular`) and `Split` (a main area with a companion pane) already adapt — see [Design system](../design-system/).
- `env.canDock` says whether the window can dock an aside right now; read it rather than inferring it from width. `env.pointer` (`fine` or `coarse`) decides hover and density.
- Logic reads `page.env.get()` and calls `page.env.watch(cb)` only when Logic itself acts on a change. Never forward the size class to the View with `page.update`.
- A WebView page reads `useEnv().sizeClass` from `@lingxia/webview/react` and sizes spacing and columns with CSS.

## Open surfaces at runtime

Pages, URLs and other lxapps open through `lx.nav`, with a `placement`:

```ts
lx.nav.go({ url: 'https://example.com' })                         // a browser tab in the main area
lx.nav.open({ url: 'https://example.com' }, { placement: 'aside' })  // docked beside the main
lx.nav.open({ page: 'player' }, { placement: ['window', 'float'], key: 'player' })
lx.nav.open({ page: 'editor' }, { placement: 'window', chrome: 'full' })
lx.nav.surface('player')                                          // a live keyed page or tab, or undefined
```

- `lx.nav.open({ page }, { placement })` opens one of **this** lxapp's pages as a `float` or a desktop `window`; an array lists fallbacks in order. A page cannot become an aside — declare an lxapp surface for your own side panel.
- `chrome: 'full'` runs a window's page to the window edge; check `lx.supports('nav.window.fullChrome')` first.
- Declared surfaces are the Control app's: `lx.control.workspace.openDeclared('assistant')`, `lx.control.workspace.get({ declared, key? })`, `collapse`, `restore` and `move`. `lx.control.terminal.open({ key, placement })` opens or reuses a named terminal.

## Build-time rules worth remembering

- Exactly one declared `main`, or one `role: float` tray popover and no main. Outside macOS and Windows the main must be the Control app.
- `launch` is valid only on a `main`; `edge` and `size` only on an `aside`; `page` and `query` only with `lxapp`.
- `url` and `native: browser` require `capabilities.browser`; `native: terminal` requires `capabilities.terminal`.
- At most one surface declares a `tray:` per platform. Tray icons are project-relative square SVG source files.
- The launch `main` is the window's root and cannot be closed.

For the complete schema, install the LingXia skill (`lingxia skill install`) and read its host-project reference. For page layout, see [LxApp pages](../lxapp-pages/) and [Layout](../../view/layout/).
