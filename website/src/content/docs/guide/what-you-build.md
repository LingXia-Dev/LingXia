---
title: What you build
description: Choose a standalone lxapp or a native host app, then add Rust capabilities where the host needs them.
sidebar:
  order: 4
---

LingXia has **two project shapes**. Rust native code is an extension layer inside a host app, not a third scaffold type.

## 01 · Standalone lxapp

A page-based app that runs inside any LingXia host. Use it for UI and page work.

```bash
lingxia new my-lxapp -t lxapp -y
```

Pages are GPU Views by default; without `-y` you can pick React or HTML in a WebView instead. State and platform calls live in Logic. `lingxia dev` runs it in the LingXia Runner on macOS or Windows, and `lingxia dev listen` runs it inside a host app already installed on a phone.

## 02 · Native host app

An installable Android / iOS / macOS / HarmonyOS / Windows app embedding one or more lxapps. This is what most products ship.

```bash
lingxia new my-app -t native-app -p macos --package-id com.example.myapp -y
```

`-p` accepts a comma-separated list: `-p android,ios,macos,harmony,windows` or `-p all`.

### Terminal- or browser-main products

On macOS and Windows the main screen can be a built-in native surface instead of an lxapp:

```bash
lingxia new my-terminal -t native-app --main terminal --control native -y
```

`--main terminal` (or `--main browser`) makes that surface the main screen and defaults to native control. `--control native` leaves out the embedded control lxapp (`controlAppId`, its bundle and `lxapp/`). `--control lxapp` keeps an embedded lxapp as the trusted [Control app](../control-app/) even when the visible main is the browser. It is still a native host app — it can open bundled or downloaded lxapps later.

## Extend a host with Rust

Add host APIs, background services, native media, or Rust-owned app logic to a native host with `#[lingxia::native]` routes and a `HostAddon`.

```rust
#[lingxia::native("notes.export")]
async fn export(/* … */) { /* native work */ }
```

The build generates a typed `@lingxia/native` client. Logic calls it from an action and hands the result to the View through `data`; a GPU View never calls a route directly. A WebView View may also call routes.

## How they combine

A real product is usually a native host app that embeds one Control app (an lxapp) and may open more bundled or downloaded lxapps. Rust extensions back the parts that need native power. The View / bridge / Logic split stays the same — see [Architecture](../architecture/) and [LxApp pages](../lxapp-pages/).
