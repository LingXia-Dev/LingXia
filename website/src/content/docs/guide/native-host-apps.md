---
title: Native host apps
description: Configure an installable multi-platform host, embedded lxapps, capabilities, surfaces, and Rust extensions.
sidebar:
  order: 7
---

A native host app is the installable product shell for Android, iOS, macOS, HarmonyOS and Windows. It owns `lingxia.yaml`, the native platform projects and a Rust host crate. Most products also embed a Control app (an lxapp); a desktop terminal- or browser-main host may omit it.

## Scaffold the source of truth

```bash
lingxia new my-app -t native-app -p macos,windows \
  --package-id com.example.myapp -y
```

A desktop product whose main screen is the built-in terminal or browser can skip the embedded control lxapp:

```bash
lingxia new my-terminal -t native-app --main terminal --control native -y
lingxia new my-browser -t native-app -p windows --main browser --control lxapp -y
```

`--main terminal|browser` is macOS/Windows only. `--control native` leaves out `controlAppId`, `resources.bundles` and the `lxapp/` tree. `--control lxapp` keeps an embedded lxapp as the trusted [Control app](../control-app/) even when the visible main is the browser.

Read the generated `lingxia.yaml` for the fields your installed CLI supports. `lingxia build` compiles it into the runtime's generated configuration; never edit those generated files.

## Keep the Control app ids aligned

When the host embeds a Control app, three values must agree:

- `app.controlAppId`
- one `resources.bundles[].appId`
- that bundle's `lxapp.json` `appId`

The launch `main` surface's `lxapp:` value must point at the same app. A mismatch either fails the build or launches the wrong content. That session is the Control app; other lxapps are guests even if they share an app id.

## Pages render natively in the host

Embedded lxapps use GPU View pages by default, drawn by the native renderer each platform SDK carries; the host keeps its own navigation and tab bars, keyboard, text input and screen-reader support around them. Saving an embedded lxapp's source during `lingxia dev` reloads it in the running host without a native rebuild.

## Capabilities and surfaces

Declare host integrations before using them: `capabilities.webview` allows WebView pages and the `<webview>` element, `browser` (which requires `webview`) the in-app browser, `terminal` the native terminal on macOS and Windows, `notifications` local and push notifications, and `autostart` user-controlled startup registration. Ordinary APIs such as the camera ask for permission when called and need no entry.

The browser's own pages (start page, history, bookmarks, downloads, settings) are an ordinary lxapp that the host supplies through `browser.webui`; LingXia ships none, and the browser hides those entries without it. `lingxia.yaml` and `lxapp.json` refuse unknown keys, and plain `http` and `ws` are refused outside a dev session.

Use the top-level `surfaces:` list to describe the main screen, asides and tray content. See [Adaptive surfaces](../adaptive-surfaces/).

## JavaScript Logic or native-only Rust

Most hosts keep `features.appService: true` and embed an lxapp with JavaScript Logic. A native-only host flips both sides together:

- `features.appService: false` in `lingxia.yaml`
- `"logic": false` in the Control app's `lxapp.json` — or no control lxapp at all for a desktop `native: terminal|browser` main

That shape keeps an HTML control lxapp (when there is one) and puts the logic in Rust. A Logic-enabled lxapp under a host with `appService: false` is rejected at startup.

## Add host-specific Rust APIs

Define host routes with `#[lingxia::native("namespace.method")]` and register them through your `HostAddon`. `lingxia build`, `check` and `dev` generate the typed `@lingxia/native` client; Logic calls it from actions or `setup`. A GPU View does not call routes itself — the action does, and the result reaches the View through `data`. These routes are not added to `lx.*`.

## Environments and release builds

`--env dev|prod` chooses the host environment, including package-id suffix and server config. `--release` chooses the compiler profile. They are independent; a shippable build typically uses both:

```bash
lingxia build --env prod --release
```

Use `lingxia package` for distributable outputs (it defaults to `--env prod`). See `lingxia build --help` and `lingxia package --help` for platform and signing flags.
