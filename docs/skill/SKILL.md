---
name: lingxia
description: Build apps on the LingXia cross-platform framework — standalone lxapps (page-based mini-apps with a View+Logic split), native host apps (Android/iOS/macOS/Harmony/Windows shells embedding an lxapp), the host's Rust native routes, and native extensions (Rust route crates other hosts link). TRIGGER on `lxapp.json`, `lingxia.yaml`, the `lingxia` / `lxdev` CLIs, `#[lingxia::native]`, `HostAddon`, `useView`, or the user naming LingXia. Not on `Page({})` alone — other runtimes share it. **Always read §"Step 0" before generating any file.**
license: MIT
allowed-tools: Read, Grep, Glob, Edit, Write, Bash(lingxia:*), Bash(lxdev:*), Bash(npm:*), Bash(npx:*), Bash(test:*), Bash(ls:*), Bash(cat:*), Bash(cargo:*)
---

# LingXia

This file routes you to the one doc you need. Read sub-files only when needed.
Assume `lingxia` is on `PATH` (`lingxia version`), but confirm the project
shape with Step 0.

API signatures are never copied into these docs: `@lingxia/logic` (and each
package's own declarations) and every CLI's `--help` are the source of truth.

## Step 0 — Decide before scaffolding

### 0a. What are you inside?

```bash
test -f lingxia.yaml   && echo "host-app"
test -f lxapp.json     && echo "lxapp"
test -f .lingxia/template.json && echo "from a template"
```

From a template: commit `.lingxia/template.json`, no other `.lingxia/` content.
`lingxia build` and `lingxia dev` run the project's `lingxia:prepare` script, so
don't run its generators yourself. See [projects from a template](./cli/lingxia.md#projects-from-a-template).

Neither matches: an empty directory, or someone else's project. Scaffold only
into an empty directory or one the user asked you to initialise; otherwise say
so and stop. Scaffolding writes pages, config, and dependencies.

### 0b. Pick the shape

1. Standalone lxapp or host app? (A vs B/C)
2. Host app: which platforms (`android`, `ios`, `macos`, `windows`, `harmony`)?
3. Host app: lxapp or native terminal/browser as the main experience; lxapp or
   Rust as host control? (B vs C)
4. View framework: View pages (TSX, no browser; the default), or React or HTML in a WebView — one per project.

### 0c. Scaffold and read the result

```bash
lingxia new hello -t lxapp -y                                   # Shape A — standalone lxapp
lingxia new hello -t native-app -p macos --package-id com.example.hello -y   # Shape B/C — host app
```

The generated tree is the authoritative layout for your CLI version. In
`pages/home/`, `index.ts` is Logic, `index.tsx` (or `.html`) is the
View, which also exports the page config. A View lxapp starts with an `i18n/en.json` source catalogue.
Pages follow the app's theme. Run `lingxia theme new` in the lxapp for its own colors.
Add a whole page with
`lingxia ui scaffold <pattern> <page>` (`lingxia ui patterns` lists them). More forms: [`lingxia new`](./cli/lingxia.md#lingxia-new).
`lingxia doctor` checks toolchains.

## The development loop

`lingxia dev` starts a session (build → install → launch → dev websocket);
`lxdev` drives it. An app from `lingxia build` has no dev websocket: `lxdev` cannot reach it.

| You changed | Do |
|---|---|
| lxapp code (View, Logic, `lxapp.json`), standalone or embedded | Save. [Auto-reload](./cli/dev-reload.md). |
| Theme files or the `theme:` id in `lingxia.yaml` | Save. Open pages keep their state. |
| Other host config, native Rust, platform projects | Re-run `lingxia dev`; it takes over the previous session. |

```bash
lingxia dev --background     # start (or take over) this project's session; returns when live
lingxia dev stop
```

**A successful build is not done.** Done means you watched the change work:

1. Navigate to it (`lxdev app nav go ...`) and use it
   (`lxdev page click '[data-testid="save"]'` or `--ref eN`, `lxdev page type`). A new control
   gets clicked.
2. Assert the effect: the page outline via `lxdev page snapshot` (`--role R --name N` to narrow,
   `--since-last` for what changed), Logic state via `lxdev app eval`. A WebView page also takes
   `lxdev page eval` (DOM). Screenshot (`lxdev page screenshot`) only visual changes.
3. Check `lxdev logs` for new errors.

`lingxia check` lists type and authoring errors without building; page Logic and View page
components are unit-tested in Node ([Unit tests](./lxapp/unit-tests.md)).

On failure, fix and repeat. Report what you observed, not what the edit should
do. Keep regressions as `lxdev test` cases: [Testing](./lxapp/testing.md).

A bare `lxdev test` runs every test. Run `lxdev test --changed` after an edit
and `lxdev test --last-failed` while fixing; run everything once before pushing.

## Shapes

```
┌─────────────────────┐                          ┌──────────────────────┐
│ View                │ ◄── page.update(…) ───── │ Logic (JS runtime)   │
│ View TSX (default), │                          │ definePage instance  │
│ or React/HTML in a  │ ──── actions.foo() ────► │ owns state + `lx.*`  │
│ WebView             │                          │                      │
└─────────────────────┘                          └──────────────────────┘
```

View never mutates `data`; it calls an action and Logic answers with
`page.update`.

| Shape | What it is | Pick when |
|---|---|---|
| **A. Standalone lxapp** | Page-based mini-app that runs in any LingXia host (e.g. macOS Runner). | UI/page work, no native shell. |
| **B. Host app + JS lxapp** | Native installable app (Android/iOS/macOS/Windows/Harmony) embedding a Control app (lxapp) whose Logic is JS. | Most product apps. |
| **C. Host app + native Rust control** | Either an HTML control lxapp with `logic: false`, or a macOS/Windows terminal/browser main with no bundled lxapp. | Rust-controlled utilities and products whose main experience is a built-in native capability. |

A JS-Logic lxapp that calls Rust routes is still B. B's id rule:
[`app`](./app/project.md#app). C's `appService`/`logic` rule:
[`features`](./app/project.md#features).

## `@lingxia/*` packages

| Package | What it is | Imported by | Typical import |
|---|---|---|---|
| `@lingxia/view` | View page primitives' types, hooks and helpers | View pages | `useLocal`, `useElement`, `useAction`, `useRead`, `useChannel`, `List`, `t`; tests: `@lingxia/view/testing` (`getByRole`, `click`, `fill`) |
| `@liulidesign/core` | Liuli: accessible View components (buttons, fields, rows, sheets, icons) | View pages | `import { Button } from '@liulidesign/core/Button'`; find a part with `lingxia ui search`, read it with `lingxia ui info <Part>`, start a whole page from `lingxia ui scaffold`; its own skill installs into the project |
| `@liulidesign/charts` | Liuli charts and stats | View pages | `import { LineChart } from '@liulidesign/charts/LineChart'`; `lingxia ui` covers it too |
| `@lingxia/webview` | WebView pages: DOM page API, `attachCanvas`; `/bridge` low-level bridge; `/react` hooks shaped as a View page's, `<Canvas>`; `/tailwind.css` role preset | lxapp View (React or HTML) | `/react`: `useView`, `useEnv`, `useAction`, `Canvas`; root: `pageReady`, `getView`, `subscribeView` |
| `@lingxia/logic` | Logic's `lx`, `defineApp`, `definePage`, `type`, `LxError` and every API type; `/mocks`, `/automation` and `/testing` for tests | lxapp Logic, tsconfig `types`, mocks, tests | [Install typing](./lxapp/core.md#install-typing) |
| `@lingxia/test` | Test authoring SDK for `lxdev test` | lxapp tests | `import { test } from '@lingxia/test'` |
| `@lingxia/native` | CLI-generated typed client (`.lingxia/`) for Rust `#[lingxia::native]` routes | lxapp Logic & View (React) | `import { native } from '@lingxia/native'` |

## Reference map

| Need | File |
|---|---|
| **Loop** | |
| `lingxia` commands: new, template, dev, build, check, package, device, api, ui, skill, upgrade, pin | [cli/lingxia.md](./cli/lingxia.md) |
| Saving an lxapp, mobile push & `--session` | [cli/dev-reload.md](./cli/dev-reload.md) |
| Drive a running session: `lxdev` app/page/device/host/browser/mock/test/logs/desktop | [cli/lxdev.md](./cli/lxdev.md) |
| Write and run tests (`@lingxia/test`, `lxdev test`) | [lxapp/testing.md](./lxapp/testing.md) |
| Gestures, clock, dialogs, baselines, profiles, presets, tags | [lxapp/testing-reference.md](./lxapp/testing-reference.md) |
| Page Logic (`mount`) and View pages (`render`) in Node | [lxapp/unit-tests.md](./lxapp/unit-tests.md) |
| Mocks and scenarios: `mocks/`, `lxdev mock`, `lingxia dev --mock`, `t.scenario.use` | [lxapp/mock.md](./lxapp/mock.md) |
| **Lxapp** | |
| Pages: the `pages/` layout, `lxapp.json`, `definePage`, `defineApp`, stores, navigation, tab bar, page chrome | [lxapp/guide.md](./lxapp/guide.md) |
| Text in several languages: catalogues, `t`, formatting, language choice | [lxapp/i18n.md](./lxapp/i18n.md) |
| Hook order, what each navigation or restart fires | [lxapp/lifecycle.md](./lxapp/lifecycle.md) |
| View pages, on the GPU or the CPU: elements, layout, hooks, events, dialogs, inputs, accessibility, 2D canvas; look up an element, prop, hook or `VIEW_*` code with `lingxia api` | [lxapp/view/authoring.md](./lxapp/view/authoring.md) |
| View pages: Tailwind classes, theme roles, transitions, drag and snap | [lxapp/view/styling-motion.md](./lxapp/view/styling-motion.md) |
| What needs a GPU, and what to show without one: glass, WebGPU, PixiJS, three, `<video>` | [lxapp/view/gpu.md](./lxapp/view/gpu.md) |
| Pages the CPU draws (`gpu: false`, TV boxes, old phones): what stays the same, what is slow | [lxapp/view/cpu.md](./lxapp/view/cpu.md) |
| `theme.json` and `themes/<id>.json`: which one applies, colours, corners, text sizes, fonts | [lxapp/view/theme.md](./lxapp/view/theme.md) |
| Device sensors: tilt and motion, compass, acceleration, turning rate, shakes | [lxapp/sensors.md](./lxapp/sensors.md) |
| View pages: game sound with Web Audio (`AudioContext`, `decodeAudioData`) | [lxapp/view/sound.md](./lxapp/view/sound.md) |
| Page state, streams, channels | [lxapp/bridge.md](./lxapp/bridge.md) |
| WebView pages: React/HTML hooks, host facts, leave guard, text inputs, page chrome CSS | [lxapp/webview/guide.md](./lxapp/webview/guide.md) |
| Logic runtime: typing, Web globals, product settings, `lx.supports`, errors; look up a member with `lingxia api` | [lxapp/core.md](./lxapp/core.md) |
| Play audio, record the microphone, live speech recognition over a WebSocket | [lxapp/audio.md](./lxapp/audio.md) |
| Size classes and per-size Views | [lxapp/adaptive-ui.md](./lxapp/adaptive-ui.md) |
| Plugins: `requirePlugin`, `lx.plugin.open`, host-opened pages, the `lingxia dev` playground, `mocks/grants.ts`, `t.app.plugin.openNative` | [lxapp/plugins.md](./lxapp/plugins.md) |
| Files: `lx://` storage, `lx.network.download`, `lx.fs`, `lx.network.upload`, quotas | [lxapp/files.md](./lxapp/files.md) |
| **Host app** | |
| `lingxia.yaml`: sections, surfaces, tray, theme, update, env | [app/project.md](./app/project.md) |
| Session classes: Control app vs control surface vs guest | [app/control-app.md](./app/control-app.md) |
| Agent/CLI control of a shipped product (`appUse`, `computerUse`, `browserUse`) | [app/agent-control.md](./app/agent-control.md) |
| Apple entry points and embedding | [app/apple-sdk.md](./app/apple-sdk.md) |
| Android URL player engine and permission gate | [app/android-sdk.md](./app/android-sdk.md) |
| Universal links / app links | [app/applinks.md](./app/applinks.md) |
| **Native Rust** | |
| `HostAddon`, `#[lingxia::native]`, sync routes, `PageState`, audience, native client, facades | [native/development.md](./native/development.md) |
| Network/privilege grants and the app registry | [native/permissions.md](./native/permissions.md) |
| Native extension crates, `Ext<T>`, platform side, `nativeExtensions` | [native/extensions.md](./native/extensions.md) |
| Find and run local programs on desktop, process channels and stdio relays | [native/program.md](./native/program.md) |
| Campaign launch screen | [native/splash.md](./native/splash.md) |
| **Ship** | |
| Publish, update keys, signing, stores, `lingxia account` | [cli/distribution.md](./cli/distribution.md) |

## Where code goes

| Job | Lives in | Surface |
|---|---|---|
| UI rendering, page state | lxapp `pages/<name>/index.tsx` (or `.html`) | View |
| Page lifecycle, state, actions (JS) | lxapp `pages/<name>/index.ts` | `definePage` Logic |
| Rust helpers, host capabilities, per-page native state | host Rust crate | `#[lingxia::native]` route, called from Logic (`@lingxia/native`, `page.native`) or a WebView View |
| Background services (push, ipc) | host Rust crate | `HostAddon::start_services` |
| Platform integrations needing predeclaration | `lingxia.yaml` | `capabilities`, `features` |
| Surfaces (windows, asides, sidebar/tray, terminal) | `lingxia.yaml` | `surfaces` |
| Bundled lxapp sources | folder + `resources.bundles` | `lingxia.yaml` |

## Symptom router

| Symptom | Where to look |
|---|---|
| Wrong control app launches / `controlAppId` matches no bundle | [project.md → `app`](./app/project.md#app) |
| `fetch()` fails from an lxapp | [permissions.md](./native/permissions.md) (host grant; default allow) |
| Is `fetch` / `setTimeout` / `URL` available in Logic? | [core.md → Web globals](./lxapp/core.md#web-globals) |
| Read/write files | [files.md](./lxapp/files.md) |
| Surface config rejected (`aside` edge, one `main`, terminal capability) | [project.md → Surfaces](./app/project.md#rules) |
| `page.update` not reaching the View | [bridge.md → State](./lxapp/bridge.md#state) |
| Native route returns `BRIDGE_METHOD_NOT_FOUND` | [development.md → Registration](./native/development.md#registration) |
| `#[lingxia::native]` compiles but the View can't call it | [development.md → Generated native client](./native/development.md#generated-native-client) |
| Stream cancel never cleans up | [bridge.md → Stream](./lxapp/bridge.md#stream) |
| `lingxia.yaml` change ignored after rebuild | [`lingxia clean`](./cli/lingxia.md#lingxia-clean) |
| iOS dev app can't reach the Mac | [`lingxia dev`](./cli/lingxia.md#lingxia-dev) |
| A save did not update the running lxapp | [dev-reload.md](./cli/dev-reload.md) |
| `lxdev test` takes too long / runs unrelated tests | [testing.md → Running](./lxapp/testing.md#running) |
| TS doesn't know `lx.foo()` / `definePage` | [Install typing](./lxapp/core.md#install-typing) |
| A View build error (`VIEW_*`) | `lingxia api <code>` (when, fix); [View authoring](./lxapp/view/authoring.md), [styling](./lxapp/view/styling-motion.md) |
| `E_PERMISSION_DENIED` naming a class | [control-app.md → Refusal](./app/control-app.md#refusal) |
