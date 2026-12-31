---
title: What is LingXia?
description: A Rust-powered cross-platform app runtime whose pages render natively on Android, iOS, macOS, HarmonyOS and Windows.
sidebar:
  order: 1
  label: What is LingXia?
---

LingXia (灵匣, "luminous vessel") is a **Rust-powered cross-platform app runtime**. You build page-based **lxapps** and the **native host apps** that ship them, from one codebase, to Android, iOS, macOS, HarmonyOS and Windows. Linux support is planned, with no date yet.

Every page is split in two:

- The **View** draws the page. By default it is a **GPU View**: TSX compiled at build time and laid out, shaped and painted by LingXia's native renderer — no browser engine involved. React or HTML in a WebView is available for existing web code.
- The **Logic** owns state, network and the `lx.*` platform API — in a JavaScript runtime, or in Rust for native work.
- A **bridge** carries state from Logic to the View and actions back.

A page gets the same layout, the same renderer and the same accessibility tree on all five platforms; text uses each system's fonts unless you bundle your own and name it in the theme, and the host keeps native chrome, text input and screen readers.

## Who it's for

- Teams shipping one product to several native platforms without parallel codebases.
- Developers who want a React-like authoring model (TSX, hooks, Tailwind classes) with native rendering and native input underneath.
- Anyone who wants one CLI to scaffold, run, test and ship (`lingxia`), and one to drive and inspect the running app (`lxdev`).

## Next steps

- [Getting started](../getting-started/) — install the CLI and run your first lxapp.
- [Architecture](../architecture/) — the View / bridge / Logic split.
- [LxApp pages](../lxapp-pages/) — write a page.
- [The View language](../../view/) — the full GPU View guide.
- [CLI](../cli/) — what `lingxia` and `lxdev` each own.
