---
title: Control app
description: Which lxapp is trusted, what only that session may call, and why an app id is not a grant.
sidebar:
  order: 8
---

A product is one app to its user, but several lxapps to the runtime: the Control app the host ships, host-bundled Settings screens, and guests the user opens later. They share the same `lx.*` surface and can even share an app id. **Whether a call is allowed is answered from the session class the host created**, not from the code that is running.

## Three session classes

| Class | Which session | How it is designated |
|---|---|---|
| **Control app** | The product's own lxapp — at most one, and only if the product has one. It opens at launch when the main surface is an lxapp, and it alone may call `lx.control` | `app.controlAppId` in `lingxia.yaml` |
| **Control surface** | A Settings screen the host itself bundles (for example Terminal Settings) | Opened by the Control app; must be host-bundled |
| **Standard app** | Guests, downloaded lxapps, anything the user opens | The default |

The classes are disjoint: a control surface reaches none of the Control app's calls, and the reverse. Re-opening the Control app as a guest elsewhere yields a Standard app with the same app id and the same code. A desktop host with `--control native` has no Control app session.

## Check before offering product settings

```ts
if (lx.app.info.role !== 'control') return  // offer nothing that needs it
await lx.control.preferences.appearance.set('dark')
```

`lx.app.info.role` is `'control'`, `'controlSurface'` or `'guest'`. `lx.control` exists for every lxapp and refuses the wrong class when called, so check the role before showing UI that depends on it.

## What only the Control app may call

Everything under `lx.control`, the calls that act on the product rather than the calling lxapp:

- `exit()`, `activate()`, `screenshot()`, `badge`, `tray`, `cache`, `update`, `autostart`
- `preferences` — the product's `language`, `appearance` and `contrast` (control surfaces may call these too)
- `sidebarActions` and `appDisplay` (the name and icon the host shows)
- `workspace` — open another lxapp or a declared surface into the main area or an aside (`lx.control.workspace.open({ app }, { placement: 'main' | 'aside' })`), and find, list, collapse, restore and move surfaces

The service environment is not part of `lx`. The Control app and control surfaces read and switch it through native routes: `native.serviceEnv.get()` and `native.serviceEnv.set({ env: 'dev' | 'prod' })` from `@lingxia/native`. `set` saves the environment for the next launch and asks the app to exit.

Everything outside `lx.control` is open to every lxapp. Every lxapp reads what it renders in from `lx.app.language` and `lx.app.appearance`, and a GPU page reads contrast from `env.highContrast`. Updates to the lxapp's own bundle stay on `lx.app.update`.

The terminal's settings, color schemes and fonts are edited only by a Terminal Settings screen, a control surface that the host supplies through `terminal.settings` in `lingxia.yaml`. They are not part of the public `lx`; the Control app opens that screen instead.

## Refusal

A call from the wrong class rejects with `E_PERMISSION_DENIED` and names the admitted class:

```text
lx.control.exit is only available in the Control app
```

Treat it as a design signal: ask the Control app to do the product work; do not retry or impersonate it. It is never the user declining (that resolves `status: 'canceled'`) and never a missing capability (`lx.supports()` answers that).

Privileges such as `downloads` and `automation` are host grants, separate from the class, and every use rechecks the live grant.

See [Native host apps](../native-host-apps/) for how `controlAppId` is set, and [Adaptive surfaces](../adaptive-surfaces/) for sidebar actions and surfaces.
