---
title: Architecture
description: The View / bridge / Logic split, and where the native GPU renderer and the host fit.
sidebar:
  order: 3
---

An lxapp is a page-based app with a strict boundary. The **View** draws. The **Logic** owns state and platform APIs. The **bridge** moves state one way and actions the other, so UI work never tangles with business work.

## The three layers

### View — draws the page

**GPU View (the default).** A page's `index.tsx` exports `render`, written in LingXia's TSX dialect: JSX over a fixed set of elements (`<page>`, `<view>`, `<text>`, `<input>`, `<scroll>`, `<List>`, …), styled with Tailwind classes. The build compiles it and lowers every class to native style or refuses it with a diagnostic. On the device, LingXia's Rust renderer lays the page out, shapes the text and paints it on the GPU: Metal on iOS and macOS, Vulkan on Android and HarmonyOS, Direct3D 12 on Windows. When a device has no usable GPU, or its driver keeps crashing, the same page is drawn on the CPU. An Android app can also leave the GPU renderer out: `android.gpu: false` in `lingxia.yaml`, or a list of the ABIs that keep it. The library is much smaller, and heavy animation is slower. The other platforms are planned for 0.42. There is no DOM and no CSS at run time. The host owns the navigation bar, tab bar, safe areas, keyboard, text input (IME) and accessibility services; the page lays out inside them, and its accessibility tree is exposed to the platform's screen reader.

**WebView.** A page can instead be React or HTML in the platform WebView, through `@lingxia/webview`. Use it for existing web code or for what only a browser engine provides. One lxapp uses one kind for all its pages.

The View renders the `data` Logic gives it, keeps only transient UI state (a draft, an open menu), and calls Logic's actions. It never calls `lx.*`, `fetch` or the network.

### Bridge — moves state and actions

Logic changes its `data` with `page.update`; the bridge delivers the changes to the View once per turn. The View calls an action; the bridge delivers it to Logic and returns the result. Streams (`async *` actions) and two-way channels use the same path.

### Logic — owns state and APIs

JavaScript Logic (`index.ts`, `definePage`) runs on [Rong](https://github.com/LingXia-Dev/Rong), LingXia's JavaScript runtime in Rust. Rong uses the system's engine where there is one (JavaScriptCore on iOS and macOS, JSVM on HarmonyOS) and QuickJS elsewhere. Logic owns durable state, network, storage and the portable `lx.*` API, with standard Web APIs such as `fetch`, timers and `URL`, but no DOM. Native hosts add **Rust** — host APIs exposed as `#[lingxia::native]` routes that Logic calls through the generated `@lingxia/native` client, background services, or a Rust-controlled host with no JS Logic at all.

```
┌──────────────────────────┐                         ┌──────────────────────────┐
│ View                     │ ◄── page.update(…) ──── │ Logic                    │
│ GPU TSX → native Rust    │        (bridge)         │ JS runtime: definePage,  │
│ renderer, or React/HTML  │ ──── actions.x() ─────► │ state, fetch, lx.*       │
│ in a WebView             │                         │ + Rust routes & services │
└──────────────────────────┘                         └──────────────────────────┘
        inside the host: navigation and tab bars, keyboard, IME, screen readers
```

> The View draws · Logic owns state · the bridge carries the rest.

## Why the split matters

- **Rendering stays simple.** The View is a function of `data` plus a little local state — easy to reason about, easy to test.
- **Logic stays portable.** Business code and platform calls live in one place, reused on every target and testable in Node.
- **The boundary is typed.** A GPU View imports its `data` and `actions` types from its own Logic (`./$types`), so calling an action that does not exist fails the build.
- **Native where it counts.** GPU pages share one renderer on all five platforms, while text input, accessibility and chrome stay the platform's own.

## Next

- [What you build](../what-you-build/) — a standalone lxapp or a native host app.
- [LxApp pages](../lxapp-pages/) — write a View and its Logic.
- [The View language](../../view/) — elements, layout, styling, state and everything else a GPU View can do.
- [Control app](../control-app/) — which session may call product-level APIs.
