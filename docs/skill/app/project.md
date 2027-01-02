# Host project

`lingxia.yaml` configures a native host with an embedded control lxapp, or a
macOS/Windows terminal/browser with native control. UI is a flat, adaptive
[`surfaces:`](#surfaces) list.

## Create

`lingxia new -t native-app` ([forms](../cli/lingxia.md#lingxia-new)). The default uses one lxapp
for the main UI and host control. `--main terminal|browser` defaults to native control: no
`lxapp/`, `controlAppId`, or `resources`; the matching capability is enabled and
`appService: false`.

The scaffold is the layout. `lingxia.yaml` is the source of truth: `lingxia build`
generates `app.json` and `ui.json` from it, so never edit those. The root `Cargo.toml` owns the
workspace (`native/` and `windows/` are members; Windows dependencies use `workspace = true`).
`native/Cargo.toml` declares only the app's own features: `lingxia build` writes the
`features` lists of `lingxia` and `lingxia-control-runtime` from `lingxia.yaml`, and passes
development and per-platform ones at build time. Never `#[cfg]` on LingXia's features.

Network hosts and privileges come from [host grants](../native/permissions.md).
Set a bundled guest's hosts in `resources.bundles[].permissions.network` when
the registry leaves its network unconstrained.

## Startup entry

`Lingxia.quickStart()` (Apple, [Apple SDK](./apple-sdk.md)), `quickStart(activity)` (Android,
[Android SDK](./android-sdk.md)) or `quickStart(context, windowStage)` (Harmony) starts the runtime
and opens the launch surface.
On Harmony the third `quickStart` argument defaults to `webview.RenderProcessMode.MULTIPLE` to isolate WebViews. Pass `null` to keep the host’s render process mode.
On Harmony, add `onBackPress(): boolean { return handleSystemBack(); }` to your entry page so the system Back pops lxapp pages; without it Back sends the app to the background.

## Sections

The scaffold's first line points editors at `.lingxia/lingxia.schema.json` for completion and typo checks; `lingxia build`, `dev` and `gen types` write it from the installed CLI.

| Section | Required | Purpose |
|---|---:|---|
| [`app`](#app) | Yes | Host identity written into `app.json` |
| [`macos` / `windows`](#macos-and-windows) | Per platform | Desktop bundle, packaging, store identity; `gpu: false` builds CPU-only without `wgpu` |
| `android` / `ios` / `harmony` | Per platform | Mobile platform settings (`ios.teamId`, SDK levels; the scaffold writes them). `android.gpu`: `false` or a list of ABIs (`[arm64-v8a]`) builds the rest CPU-only; `ios.gpu: false` and `harmony.gpu: false` (default `true`) build CPU-only without `wgpu` — much smaller library, slower heavy animation |
| [`surfaces`](#surfaces) | For product hosts | Adaptive UI (generates `ui.json`) |
| [`features`](#features) | Recommended | Native Rust compile-time switches |
| [`capabilities`](#capabilities) | Recommended | Predeclared platform/runtime integrations |
| [`theme`](#theme) | Optional | The product's theme (`themes/<id>.json`) and default appearance |
| [`settingsDestination`](#settingsdestination) | Optional | Target of the host Settings entry |
| [`resources`](#resources) | Conditional | Bundled lxapp sources |
| [`privateNetwork`](#privatenetwork) | Optional | Names that may resolve to private addresses |
| [`splash`](#splash) | Optional | Launch screen |
| [`assets`](#assets) | Optional | Raw host files |
| [`browser`](#browser) | Optional | In-app browser preferences and webui |
| [`terminal`](#terminal) | Conditional | The terminal's settings lxapp |
| `appLinks` | Optional | [App link hosts](./applinks.md#applinkshosts) |
| `webCredentials` | Optional | [Password hosts](./applinks.md#webcredentialshosts) |
| [`update`](#update) | Optional | In-app update keys and channel |

## `app`

- `projectName` — technical id (paths, crate, artifacts).
- `packageId` — OS id for every platform (required). Set `android.packageId` /
  `ios.bundleId` / `macos.bundleId` / `windows.appId` / `harmony.bundleName`
  only when that store listing differs. The env suffix still applies.
- `productName` — display name (required); fallback for locales missing from
  `productNames`.
- `productNames` — optional locale → name map (`zh-CN: 我的应用`). The launcher
  follows the system language; window title, tray, and
  `lx.host.info.productName` follow the product's display language.
- `languages` — what the product speaks, first = fallback (default `[en-US, zh-CN]`;
  `lingxia new --languages`). The host's language is one of them, and the build declares
  them to the OS's per-app language picker.
- `i18n/<tag>.yaml` at the project root (optional) — the product's own words for
  LingXia's strings, keyed as LingXia names them (`file_chooser: { filter_label:
  "Showing {filter}" }`), or a language LingXia lacks. An unknown key or a changed
  argument stops the build; a missing key reads in English.
- `productVersion` — semver, stamped into every OS package. Do not edit
  version fields in platform projects.
- `platforms` — `macos`, `windows`, `ios`, `android`, `harmony`.
- `lingxiaServer`, `lingxiaId` — see [Environment](#environment).
- `controlAppId` — the Control app: the product's own lxapp; it opens at launch
  when the main surface is an lxapp, and it alone may call `lx.control`. Its
  version is not configured; the CLI derives it from the bundle.

`app.controlAppId` = a
`resources.bundles[].appId` = that bundle's `lxapp.json.appId`. A launch `main`
lxapp uses the same id; the build rejects mismatches.

`controlAppId` may be omitted only by a macOS/Windows native-main host with
`features.appService: false`.

## `settingsDestination`

Desktop Settings target; omitted means no Settings entry. Pick one `kind`:

- `controlAppPage` — `appId` and `page` of the control lxapp.
- `browserControlPage` — `route` of the browser control UI.
- `nativeAction` — an `actionId` the host declares in `HostAddon::configure_static_settings_targets`
  (`catalog.register_native_action(source, id)`) and handles in `install_native_settings_actions`
  (`registrar.register(id, || …)`); an undeclared id fails startup.

`query` (first two kinds only) takes scalar or null values.

## `theme`

The product's theme is `themes/<id>.json` beside `lingxia.yaml`: the same format as an lxapp's
`theme.json` ([format](../lxapp/view/theme.md)) with one color more, `shell`. Every
lxapp without a `theme.json` of its own renders with it; an lxapp's own theme is completed from the
LingXia default, never from the host's; only a `font` it leaves out is the host's.

- `theme: <id>` names it; it may be left out when `themes/` holds one file. The map form is
  `theme: { id: ocean, defaultAppearance: dark }`.
- The id is the file's name: lowercase words with dashes. Every file directly in `themes/` is a theme; one that others
  `extends` goes deeper (`themes/shared/brand.json`). `lingxia theme new themes/<id>.json` starts one.
- `lingxia build` checks every file in `themes/` and fails on any contrast miss.
- `theme.light` / `theme.dark` are errors: colours come only from theme files.
- Native chrome takes roles: around a page (navigation bar, tab bar, pull-to-refresh, transition
  floor) the roles of that page's theme; product chrome (desktop shell, capsule and its menu, side panel, browser bars) the host theme's.
  `shell` is the ground around pages: only a host theme sets it, and left out it is computed from `canvas`.
  Without a host theme product chrome keeps its own colours and pages use the LingXia default.
- `defaultAppearance` applies until the user picks a scheme
  ([product settings](../lxapp/core.md#product-settings)); an lxapp's own
  `appearance` overrides both. The embedded browser's chrome and built-in
  pages follow the product scheme too.

## `update`

`trustedPublicKeys` (1–2 keys, two for rotation; direct prod updates only), `channel` (the default
for platforms not listed), `platforms.<p>: direct|store`, and `checkInterval` (`m`, `h` or `d`;
at least 15m).

- `direct` downloads the LingXia feed and self-installs. `store` never
  self-installs: `lx.control.update.check()` reports the version, the built-in
  prompt (at most once per 3 days per version) or the result's `apply()` opens
  the store listing, and `lx.supports('control.update')` is false.
- Store updates need no keys and reuse the existing `ios.store` / `macos.store`
  / `harmony.store` / `windows.store` identity. Publish the feed entry only
  after the listing is live.
- Defaults: iOS and Harmony `store`; Android, macOS, Windows `direct`. The value
  is baked into the build; a store-installed process is always `store`.
- Without `checkInterval` the host app and the Control app are checked once per
  process; with it (for always-on devices), after each interval too. A
  downloaded Control app update still applies only on `lx.app.update.apply()` or
  the next cold start; until then `lx.app.update.pending` holds it, and a re-check
  of the same download does not change it. Without a `pending.watch` subscriber,
  LingXia asks once per version whether to restart; lxapp.json
  `"update": { "prompt": false }` turns that off.
- Minting keys and publishing: [Distribution](../cli/distribution.md#update-signing-keys).

## Environment

`--env dev|prod` selects the host build environment: `build`/`dev` default to
`dev`, `package` to `prod`. Lxapp channels (`release|draft`) and the `--release`
compiler profile are independent. There is no `preview` env; use `draft` or
a dev build for testing.

| Env | Package id suffix | Launcher icon |
|---|---|---|
| `dev` | `.dev` | red `D` badge |
| `prod` | none | unmodified |

Envs install side by side. The default lxapp channel is always `release`,
independent of the running service env; an omitted selector keeps the channel a
running lxapp already has. An explicit `channel: 'draft'` works
on any host. Lxapp installs and data are kept per channel and per service
env.

`app.lingxiaServer` is optional: one URL, or a map per env, which may omit an
env (that build has no service server). A prod build can switch
service servers at runtime; package id, icon, and signed App Link entitlements
stay with the build env. Read the build env with `lx.host.info.buildEnv` (JS) or
`lingxia::app::env()` (Rust), and the running service env with
`native.serviceEnv.get()` (`@lingxia/native`, Control app or a control surface) or
`lingxia::app::service_env()` (Rust).

## `features`

- `appService` (default `true`) — JS Logic runtime. Set it to `false` for
  native control; any control lxapp must also set `"logic": false` or startup
  rejects it. JS-Logic lxapps need it `true`.
- `devtools` (default `false`) — devtools hooks; `lingxia dev` enables it
  transiently. A `lingxia build --release` refuses it.
- `fastView` (default `false`) — release builds compile a View page's per-frame
  crates for speed: smoother pages for about 1.6 MB more library. Debug builds
  always optimise the View's hot crates. Don't hand-write `[profile.*.package.*]`
  lists; a crate the host manifest does tune keeps its setting.

Browser, terminal, and proxy runtime features come from `capabilities`.

## `capabilities`

Build-time integrations (all default off). APIs such as camera request
permission when called and need no entry here.

- `notifications` — `lx.host.notification`
  and, on iOS/Harmony, push tokens. Declaring never prompts.
- `webview` — WebView pages and the View `<webview>`; off, the app carries no web engine, and a
  build whose lxapps use either fails. For an optional embed, call `lx.supports('webview')` in the
  page's Logic file and mount the element only when true: that page is then allowed. Required by
  `browser`.
- `browser` — the in-app browser; see [`browser`](#browser).
- `terminal` — the built-in terminal (desktop); required by `native: terminal` and by
  [`terminal`](#terminal). Setting `macos.gpu: false` or `windows.gpu: false` disables the
  terminal, its surfaces and settings on that target. Provide a non-terminal root there.
- `proxy` — the in-app browser's HTTP proxy (desktop); requires `browser`.
- `autostart` — `lx.control.autostart` (macOS/Windows, Control app). Declaring
  never registers the app.
- `appUse`, `computerUse`, `browserUse` — agent control; see
  [Driving a shipped product](./agent-control.md).
- `audioRecord: true` — `lx.audio.record` for the Control app, and for guests whose
  [registry grant](../native/permissions.md) names `microphone`. A list of ids
  (`[my-guest]`) lets those guests record without a grant. It adds Android's
  microphone permission; the Runner always records.
- `mediaCapture` — realtime capture tracks, each `true` or omitted:
  `{ visual, systemAudio, microphone }`; declare only the tracks you need.

## `browser`

Requires `capabilities.browser: true`. `bookmarks` (default `true`) shows
bookmark chrome. `webui` is the browser's system pages (History, Bookmarks,
Downloads, its Settings), an `app.lingxia.browser` lxapp the host supplies as a
project-relative `path:` (CLI-built) or an npm `package:` you publish with prebuilt
`lxapp.json` + `dist/` (optional `version:`). LingXia ships none; without it the
chrome hides those entries, and `settingsDestination: browserControlPage` is a
config error.
Its entry page, a View page, shows over a blank tab. Address-bar words open it
unpresented with the query `{ search, tabId }`: it opens the results with `tabs.open`.
`platforms` limits the browser runtime to the listed targets; omit it or use an
empty list for all targets. A mobile-only browser uses `[ios, android, harmony]`.

```yaml
browser:
  platforms: [ios, android, harmony]
  webui:
    path: browser
```

`controlAppId` is the Control app, never the browser UI.

## `terminal`

Optional, with `capabilities.terminal: true`. `settings` is the terminal's settings
lxapp, appId `app.lingxia.terminal-settings`. Its runtime alone mounts
`lx.control.terminal.{settings,colorSchemes,fonts,conpty}`, typed by
`ControlSurfaceTerminalApi` from `@lingxia/logic/internal/terminal-settings`
(cast `lx.control.terminal` to it). The host supplies it as a `path:` or a `package:` (optional
`version:`), as `browser.webui`; LingXia ships none, and without it the terminal
has no settings screen.

```yaml
terminal:
  settings:
    path: terminal-settings
```

## `resources`

`resources.bundles` lists `{ type: lxapp, appId, path }` entries.

- `appId` must equal the bundle's `lxapp.json.appId` and be unique.
- Use `path:` or `package:` (optional `version:`), never both. With neither,
  `type` and `appId` declare an id supplied by the update provider.
- Bundles do not decide what opens; `controlAppId` and `surfaces` do.
- `{ type: lxplugin, lxPluginId, path | package }` ships a plugin: it installs
  offline, and an installed or downloaded version older than it never runs.
  Newer versions still arrive through updates.
- When embedding an lxapp with `lxplugin-lock.json`, put each original archive
  at `lxplugin/<id>/<lowercase-sha256>.lxplugin` under the host project root.
  The CLI checks and embeds those exact bytes.

## `privateNetwork`

```yaml
privateNetwork:
  hosts: [erp.corp.example.com, '*.intra.example.com']
```

Use lowercase names or `*.` followed by at least two labels. Omit schemes,
ports and paths. IPs, `*`, `.local` and `localhost` are invalid here.
The Control app needs only this list. A guest's network grant must also
match the host exactly or by `*.suffix`. Set a bundle's `permissions.network`
to `['*', 'erp.corp.example.com']` for the public network plus that listed host.
The guest grant may include `.local` names. Test in the host's own `lingxia dev`
session. TLS trusts public CAs only. A company CA fails.

## `splash`

A generated launch screen, held until the home page renders, then faded out.

- `image` — aim for a 9:16 PNG. Upright phones always show it. Other windows need at least 70% in sight.
- `landscapeImage` — PNG near 16:10 for windows wider than high. Keep text and logos centred in both images.
- `mark` — PNG where neither image fits. Aim for 288–576 px of visible artwork at 3 px per point. Defaults to the app icon.
- On HarmonyOS only tablets wait for a window size. Other devices keep `image` even sideways or unfolded.
- `minDuration` — ms from process start (default 600).
- The ground is the dominant colour of the `image`'s border, in both
  appearances; give both images the same flat edge. Without an image, it is the
  host theme's `canvas`, light and dark.

A campaign screen after launch: [Launch screen](../native/splash.md).

## `assets`

`assets: <dir>` bundles host files, read in Rust with
`lingxia::assets::read("relative/path")`. Lxapps go in `resources`.

## `macos` and `windows`

- `macos` — `deploymentTarget`, `targetName`, optional `executableName`, optional
  `bundleId`, optional `store:` (App Store Connect identity), optional `arch`:
  `arm64` (default), `x86_64`, or `universal`. Packages build it and
  `lingxia publish` refuses one missing a declared slice; installed Macs whose
  CPU a later update drops keep their current version. Optional
  `dmg.background`: a 660×400 PNG (`@2x` sibling for Retina) replacing the
  built-in drag arrow behind the `--dmg` window. Optional `scriptInterrupt:
  true` stops a runaway View script at once through JavaScriptCore private
  SPI; leave it off for the Mac App Store. Optional `gpu: false` (default
  `true`) compiles out the GPU renderer so pages draw on the CPU with a smaller
  binary and memory footprint.
- `windows` — optional `executableName`, `publisher` (MSIX Identity Publisher,
  a distinguished name; required for MSIX except `--self-signed`),
  `publisherDisplayName` (default the `O=`/`CN=` of `publisher`; it also feeds
  the uninstall entry's Publisher and the executable's CompanyName, never the
  product name), optional `appId`, optional `store:` (Partner Center id).
  `extraFiles: [path, ...]` copies files beside the executable.
  Installed builds keep data under `%LOCALAPPDATA%\<appId>`, keyed by the app
  id (never `productName`, so renaming keeps data); `portableData: true` keeps
  it under `<launcher-dir>/data/<appId>`. `jsEngine: jscore` runs Logic and
  View on JavaScriptCore in place of the default `quickjs`.
  Optional `gpu: false` (default `true`) compiles out the GPU renderer for a
  smaller CPU-only build.

`executableName` selects a build target, never a display name. Omit it for a
single executable; Windows also respects Cargo `default-run`. Ambiguous builds
require an explicit selection. Product launcher names follow the system language.

Microsoft Store identity mapping: [Distribution](../cli/distribution.md#microsoft-store).

### Without the GPU renderer

`gpu: false` under any platform (`android` also takes the ABIs to keep the GPU for) makes a smaller app whose
pages the CPU draws. Everything in a page works but [what needs a GPU](../lxapp/view/gpu.md):
glass is solid, `requestAdapter()` resolves to null and `<video>` fails with `E_NOT_SUPPORTED` (Android plays
files, not pushed streams). The build names the pages that use the last two in lxapps bundled by `path`. On desktop, `lx.media.preview` of
videos alone rejects with the same code, and the [terminal](#terminal) is left out.

With the GPU renderer built in, a device whose GPU fails draws on the CPU by itself, so handle the same cases.

`gpu` and `capabilities.webview` are independent: a tray app or the like can turn both off.

## Surfaces

The host maps surfaces to windows/panels/sidebars/tabs/trays by screen size.
Use this list for all platforms; there are no per-platform UI blocks or
`sidebar:` field.

### Fields

Each entry starts with exactly one content key, which is also its identity:

| Field | Type | Description |
|---|---|---|
| `lxapp` | string | An lxapp by appId. Roles `main` \| `aside` \| `float`. |
| `url` | string | A managed-browser page (needs `capabilities.browser`). Only `role: main` on macOS and Windows. |
| `native` | string | `terminal` (main or aside) or `browser` (main), macOS/Windows. |
| `role` | `main` \| `aside` \| `float` | Required. `float` = tray popover (needs `tray:`). |
| `launch` | bool | Open on start; at most one `main`. Omit for a tray-launched app. |
| `page` | string | Page name from `lxapp.json`, never a path. Omitted or removed by a home update → initial page. |
| `query` | object | Page parameters: string, number, boolean, or null. |
| `edge` | `start`\|`end`\|`top`\|`bottom` | Aside side; `start`/`end` follow the display language (`end` is the right in a left-to-right one). Default `end`, terminal `bottom` (`top`/`bottom` only). |
| `size` | object | Aside size hint, e.g. `{ width: 320 }`. |
| `tray` | object | `{ icon?, label?, action?, exclusive?, size? }`; `action` is `toggle` or `activate`. |
| `platforms` | string[] | Availability filter, a subset of `app.platforms`. Omitted = all; never empty. |
| `guests` | bool | Any lxapp may show it with `lx.nav.go({ declared: id })`; default only the Control app. Not on `float`. |

### Rules

- Exactly one declared `main` (or one `role: float` tray popover and no main).
  On other targets than macOS/Windows it must be the Control app.
- At most one `main` sets `launch: true`; `launch` is invalid elsewhere.
- `edge` and `size` only on `aside`; `page` and `query` only with `lxapp`.
- `url` and `native: browser` need `capabilities.browser`; `native: terminal`
  needs `capabilities.terminal`.
- A content key repeats only across mutually exclusive `platforms`.
- At most one `tray:` per target platform.
- Each `lxapp` surface's app is in `resources.bundles` or provided at runtime.
- The launch `main` is the window's root and cannot be closed.

### Example

```yaml
capabilities:
  browser: true
  terminal: true

surfaces:
  - lxapp: my-home       # main screen: your lxapp, by appId
    role: main
    launch: true
    tray:
      icon: icons/tray.svg
      label: My App
      action: activate
  - lxapp: assistant     # companion lxapp docked at the inline end
    role: aside
    edge: end
    size: { width: 320 }
  - native: terminal     # built-in terminal (needs capabilities.terminal)
    role: aside
    edge: bottom
    guests: true         # any lxapp may lx.nav.go({ declared: 'terminal' })
    platforms: [macos, windows]
```

On any platform, open a browser aside at runtime with `lx.nav.open({ url }, { placement: 'aside' })`.

### Sidebar actions and app name

The Control app declares desktop sidebar entries with
`lx.control.sidebarActions.replace([...])` on every Logic launch (`lingxia api lx.control.sidebarActions`);
icons follow tab-bar [`icon`](../lxapp/guide.md#icons) rules, and pins are the user's.
`lx.control.appDisplay.update({ name, icon })` sets the name and icon the sidebar, switcher and pins
show; call it on every launch. A live lxapp has one handle, its `AppSurface`:
`lx.control.workspace.open({ app }, { placement })`, `lx.control.workspace.get({ app })` and
`lx.control.workspace.openDeclared(id)` return the same object.

### Tray apps

A `tray:` entry adds a menu-bar (macOS) or system-tray (Windows) item:

- **Dock + tray** — `role: main` with `tray:`; the tray summons the window.
- **Tray only** — add `exclusive: true`: no dock/taskbar icon.
- **Tray popover** — `role: float` with `tray:`; `tray.size` sets the popover
  (default 360×420). Omit `main`. Set `page` and optional `query` on the surface.

The popover loads at launch and keeps its stack while hidden. The tray restores
the current page. Links and notification taps for that lxapp open in the same
panel. If a main takes over the lxapp, the tray focuses it.

The runtime tray content (`lx.control.tray.*`) and badge (`lx.control.badge.*`) are
Control-app APIs ([Control app](./control-app.md)).

### Terminal and browser mains

Text in a terminal is clickable only for the URL schemes, file types and
directories the host registers in Rust
([Terminal links](../native/development.md#terminal-links)); `lingxia new --main
terminal` registers `https` and `http`.

A terminal main is the default workspace; open or reuse a named one with
`lx.control.terminal.open({ key: 'project-a', placement: 'main' })`. Equal
keys reuse one workspace; `lx.control.workspace.get({ declared: 'terminal', key: 'project-a' })`
returns its live handle. `native: browser`
opens an empty tab in the managed browser; use a `url:` main for a fixed target.

## Icon paths

`tray.icon`: project-relative SVG source, no absolute paths or `..`, ≤ 512 KB,
square viewport from 16×16 to 512×512 px. The build converts it into platform
resources; use source files, not generated lxapp runtime assets.

## Pitfalls

- Adding Settings or Downloads as surfaces — they are built-in browser pages.
- Expecting hidden surfaces to destroy WebViews — hiding keeps state.
- A `lingxia` on `PATH` that does not match the project's LingXia version.
