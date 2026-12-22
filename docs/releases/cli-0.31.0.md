# LingXia 0.31.0 (preview)

**This is a preview release.** It ships the CLI, the Runner and the npm
packages of the 0.31 line, for building standalone lxapps and moving 0.30
WebView lxapps onto the new line. Some features are unfinished. The 0.31 crates and SDKs are not published, so
host-app projects (`lingxia.yaml`) keep building with the 0.30.1 CLI.

## Install

It is marked as a pre-release, so it installs only by name; the installers and
`lingxia upgrade` on a 0.30 CLI never pick it.

```bash
curl -fsSL https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.sh | LINGXIA_VERSION=0.31.0 sh
```

```powershell
$env:LINGXIA_VERSION = "0.31.0"; irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex
```

The installers also write the agent skill to `~/.agents/skills/lingxia` (linked
for Claude Code), or bring an existing copy up to date; one you edited or linked
is kept. `LINGXIA_NO_SKILL=1` leaves it alone.

## What a new project gets

- GPU View pages by default; React or HTML in a WebView at the prompt.
- `@lingxia/*` packages at `~0.31.0`. `@lingxia/view` and `@lingxia/logic` are
  new packages.
- Liuli, LingXia's GPU component library, as `@liulidesign/core`,
  `@liulidesign/charts` and the `@liulidesign/jinshu` editor (`0.1.0-preview.1`).
  `lingxia ui search` finds their parts once they are installed.
- `lx.host.info.formFactor` (`mobile` or `desktop`, as tab-bar `showOn`; a tablet
  is `mobile`) for what a page offers only on phones or only on desktops. Logic
  decides and passes a flag in page data; Views have no device facts.
- Templates: `lingxia template add` on an installed template updates it, and a
  template can name its host's theme (`"host": { "theme": … }`), which
  `lingxia dev` uses for apps without their own `theme.json`.

## Moving a 0.30 lxapp

The Logic API changed shape: `App()`/`Page()` became `defineApp`/`definePage`,
`lx` is imported from `@lingxia/logic`, and the flat calls moved into namespaces.
`lingxia upgrade` moves the versions only; the code is yours, or your coding
agent's, to change. Work top to bottom and run `lingxia check` after each step:
it lists what is left, file by file. A name not in the tables:
`lingxia api <old name>` prints the nearest members.

### 1. Versions and dependencies

```bash
lingxia upgrade -y          # @lingxia/* ranges and lxapp.json minRuntime; no code
npm install @lingxia/logic@"$(node -p "require('./package.json').dependencies['@lingxia/types']")"
```

Logic now imports everything from `@lingxia/logic`, which 0.30 projects lack.

### 2. tsconfig (React and HTML projects)

A stale tsconfig fails `lingxia check` with `TS6307 … is not listed within the
file list`. Change:

- `tsconfig.logic.json`: replace `"noEmit": true` with `"emitDeclarationOnly": true,
  "declarationDir": "./.lingxia/logic-decl"`; add
  `"@lingxia/native": ["./.lingxia/native.logic.ts"]` to `paths`; add
  `".lingxia/logic-types/**/*.d.ts"` and `".lingxia/native.logic.ts"` to `include`.
- `tsconfig.view.json`: add `"allowImportingTsExtensions": true` and
  `"rootDirs": [".", "./.lingxia/types"]`; drop `"pages/**/contract.ts"` from
  `include`; add `"references": [{ "path": "./tsconfig.logic.json" }]`.

### 3. Logic entries

| 0.30 | Now |
|---|---|
| global `lx` | `import { lx } from '@lingxia/logic'` in every Logic file that uses it |
| `App({ … })` | `export default defineApp({ … })` |
| `App({ globalData })` | `defineStore` in a shared module |
| `Page({ data, onLoad, myAction })` | `export default definePage({ data, setup: page => ({ onLoad, actions: { myAction } }) })` |
| `this.data` / `this.setData({ … })` | `page.data` / `page.update(d => { d.x = … })` |
| `contract.ts` with `PageContract<D, A>` | delete it; the View takes `import type page from './index.ts'` and `useLxPage<typeof page>()` |

### 4. API names

| 0.30 | Now |
|---|---|
| `showToast` / `hideToast` | `lx.ui.toast(message, options)`, which returns a handle with `dismiss()`; `icon: 'loading'` is `loading: true`, `mask` is `modal` |
| `showModal` | `lx.ui.confirm({ title, message, confirmText, cancelText })` → `boolean`; `lx.ui.alert` for one button |
| `alert` / `confirm` / `showActionSheet` | `lx.ui.alert` / `lx.ui.confirm` / `lx.ui.actionSheet` |
| `navigateTo` / `redirectTo` | `lx.nav.go({ page, params })`, which returns the page's handle at once: await its `.opened` or `.result` / `lx.nav.go({ page }, { replace: true })` |
| `navigateBack` / `reLaunch` / `switchTab` | `lx.nav.back()` / `lx.nav.reset({ page })` / `lx.nav.go({ tab })` |
| `navigateToApp` / `navigateBackApp` | `lx.nav.go({ app })` / `lx.nav.leaveApp()` |
| `surface.openPage` / `surface.openUrl` / `shell.openApp` | `lx.nav.go({ page \| url \| app }, { placement })` |
| `surface.openDeclared` / `shell.openDeclared` | `lx.host.workspace.openDeclared(id)` |
| `shell.getApp` / `shell.getDeclared` / `surface.getByKey` | `lx.host.workspace.get({ app } \| { declared, key })` |
| `shell.setAppDisplay` / `setMoreActions` | `lx.shell.appDisplay.update` / `lx.app.moreActions.replace` |
| `tabBar.update` / `navigationBar.update` | `lx.app.tabBar.update` / `page.navigationBar.update` |
| `startPullDownRefresh` / `stopPullDownRefresh` | `page.refresh()`; the indicator holds until `onRefresh` settles |
| `setDeviceOrientation` | `page.orientation.lock` / `unlock` |
| `getStorage()` | `lx.storage.get` / `set` / `delete` / … directly |
| `env.USER_DATA_PATH` / `env.USER_CACHE_PATH` | `lx.fs.userData` / `lx.fs.userCache` |
| `downloadFile` / `uploadFile` | `lx.network.download` / `lx.network.upload` |
| `getNetworkInfo` / `onNetworkChange` | `lx.network.status.get` / `watch` |
| `getWifiList` / `connectWifi` / `getConnectedWifi` / `onWifiConnected` | `lx.network.wifi.list` / `connect` / `current` / `onConnected`; `startWifi`/`stopWifi` are gone |
| `getAppInfo` / `getDeviceInfo` / `host.getBaseInfo` | `lx.app.info` / `lx.device.info` / `lx.host.info` (properties) |
| `getScreenInfo` / `getSystemSetting` / `getLocation` | `lx.device.screen` / `lx.device.systemSettings` / `lx.device.location` |
| `onDeviceOrientationChange` / `onKeyDown` / `onKeyUp` | `lx.device.orientation.watch` / `useKeyCommand` in a GPU View; a WebView page's own `keydown` |
| `vibrateShort` / `vibrateLong` | `lx.device.haptics('short' \| 'long')` |
| `makePhoneCall({ phoneNumber })` | `await lx.openExternal('tel:…')`; rejects `E_NOT_FOUND` (`reason: 'noAppForUrl'`) where nothing can call |
| `scanCode` / `pickMedia` / `pickFile(s)` / `pickDirectory` | `lx.pick.code` / `lx.pick.media` / `lx.pick.file(s)` / `lx.pick.directory` |
| `previewMedia` / `saveImageToPhotosAlbum` / `saveVideoToPhotosAlbum` | `lx.media.preview` / `lx.media.saveToLibrary` |
| `getImageInfo` / `getVideoInfo` / `extractVideoThumbnail` / `compressImage` / `compressVideo` | `lx.media.imageInfo` / `videoInfo` / `videoThumbnail` / `compressImage` / `compressVideo` |
| `getUpdateManager()` | `lx.app.update.onReady` / `onFailed` / `apply` |
| `host.checkUpdate` / `host.claimCustomUpdate` | `lx.host.update.check` / `claim` |
| `host.setBadge` / `host.getServiceEnv` / `host.toggleServiceEnv` | `lx.host.badge.set` / `lx.host.serviceEnv.get` / `set` |
| `host.displayLanguage` / `host.appearance` | `lx.app.language` / `lx.app.appearance` to read; `lx.host.languagePreference` / `appearancePreference` to set (Control app) |
| `host.control` | gone; `lx.app.info.role` says whether this is the Control app |
| `tray.*` / `terminal.*` | `lx.host.tray.update` / `onClick` / `menu`; `lx.host.terminal.*` |

### 5. WebView View

- `<LxNavigator url="…">` (or `page`, `openType`, `delta`, `query`, `as`) is now
  `<LxNavigator to={{ url } | { page, params } | { tab } | { app } | { back: n }}>`,
  with `replace`, `reset` and `placement` props.
- `LxPicker` is gone: use `<select>` and `<input type="date|time">`.
- `createVideoContext`: drive HTML `<video>` in the View.
- `useLxHost().os` / `.formFactor` and `useLxViewEnvironment().platform` are gone:
  read `lx.host.info.formFactor` or `lx.host.info.os` in Logic and pass the result
  in page data.

Done when `lingxia check` reports no problems and the pages work under `lingxia dev`.

## Known gaps

- No 0.31 crates or SDKs: host apps and Rust native extensions need the 0.30.1
  CLI; the preview CLI's `lingxia new -t native-app` pins SDKs that do not exist yet.
- The Runner ships for macOS (arm64, x64) and Windows x64 only.
