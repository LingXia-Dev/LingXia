# LingXia 0.32.0 (preview)

**This is a preview release** of the 0.32 line: the CLI, the Runner and the npm
packages, for standalone lxapps. The 0.32 crates and SDKs are not published, so
host-app projects (`lingxia.yaml`) keep building with the 0.30.1 CLI.

0.32 breaks 0.31 lxapps in the ways listed under "Moving from 0.31". Nothing
keeps the old names working.

## Install

It is marked as a pre-release, so it installs only by name.

```bash
curl -fsSL https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.sh | LINGXIA_VERSION=0.32.0 sh
```

```powershell
$env:LINGXIA_VERSION = "0.32.0"; irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex
```

## Moving from 0.31

- **Packages.** Set every `@lingxia/*` range to `~0.32.0` and `minRuntime` in
  `lxapp.json` to `0.32.0`.
- **`@lingxia/types` is part of `@lingxia/logic`.** Drop the `@lingxia/types`
  dependency. Imports and tsconfig `types` move with it:
  `@lingxia/types/x` → `@lingxia/logic/x`, `@lingxia/types/logic-globals` →
  `@lingxia/logic/globals`, `@lingxia/types/testing` →
  `@lingxia/logic/catalogue`. `@lingxia/logic` is ESM only.
- **React hooks are named and shaped as the GPU View's.**
  `useLxPage` → `useView`; `useLxHost` and `useLxViewEnvironment` → `useEnv`
  (`theme` is `appearance`, `hourCycle` is `'h12' | 'h23'`); `useLxStream` →
  `useStream` (start with `start(payload)`, fold chunks in `onData`);
  `useLxChannel` → `useChannel` (`onData` instead of `last`, `connect()` instead
  of `reopen()`); `useLxLeaveGuard` → `useLeaveGuard` (answer `pending` with
  `answer(leave)`). New: `useAction` and `useRequest`.
- **`@lingxia/html`:** `getPage`/`subscribePage` → `getView`/`subscribeView`,
  `getHost`/`subscribeHost` → `getEnv`/`subscribeEnv`.
- **Navigation.** `lx.nav.go` always returns a Promise; `lx.nav.open` always
  returns its `PageHandle`/`PageSurface` synchronously.
- **Removed:** `LxNavigator`, `LxMediaSwiper`, `<lx-navigator>`,
  `<lx-media-swiper>` and `@lingxia/elements` (navigate with `lx.nav.go`; use a
  GPU page with Liuli Carousel or Lightbox for media). The ES5 WebView target:
  `view.target: 'es5'`, `@lingxia/polyfills` and the `es5` entries of
  `@lingxia/bridge` and `@lingxia/html`; WebView pages run as ES2020.
- **Renamed values:** `BannerOptions.background` `'system'` → `'auto'`,
  `SurfaceInteraction.dismiss` `'tap_outside'` → `'tapOutside'`;
  `lx.pick.code` formats use the Web `BarcodeDetector` names (`bar_code` and
  `datamatrix` are gone). Automation DTOs are camelCase.
- **CLI.** `lingxia devices|install|uninstall|launch` → `lingxia device
  list|install|uninstall|launch`. `lingxia icon --check` is `--preview`;
  `icon --out` and `package --msix` are gone.
- **`lxdev`.** `lxdev device set --preset` takes a size (`phone`, `fold`,
  `trifold`, `pad`, `desktop`) or an id from `lxdev device presets`; `--id` is
  gone. Appearance is `auto`, not `system`.

## Pages

- A signed macOS app runs its GPU pages on the JIT. Before, a Developer ID
  build (including the 0.31 Runner) was killed with `CODESIGNING / Invalid Page`
  on its first compiled call. `lingxia build` now signs with
  `com.apple.security.cs.allow-jit`; without it a page runs interpreted.
- `<list>` is a scrollable list to assistive technology.
- Theme stylesheets a page imports hot-swap under `lingxia dev`.

## Runtime

- `lx.device.permission` covers location, camera and photos on every
  platform.
- iOS: number, decimal and phone keyboards get a Return key.
- iOS and HarmonyOS: the capsule stays right under a modal top layer.
- Android, iOS and HarmonyOS measure an immersive bottom tab bar's inset.

## CLI

- The Developer ID signature keeps the entitlements the app was built with
  (associated domains, device access) instead of only
  `LINGXIA_APPLE_ENTITLEMENTS`'s, and drops `get-task-allow`.
- `lingxia doctor` exits 1 on a blocking failure; `device list`, `doctor`,
  `check` and `version` take `--json`.

## Types

- `lx.ui.toast(error)` accepts a caught error and refuses a plain object.
- Managed file paths are branded `ManagedPath`; `UpdateReadyInfo.channel` is an
  `LxAppReleaseType`.
- Tests can answer a system pick dialog with `data: 'empty'`.
