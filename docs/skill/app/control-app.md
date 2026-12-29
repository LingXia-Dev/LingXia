# Control app

Which lxapp session is trusted, and what each class may call. A session's class
is fixed by the host when it creates the session; nothing in a manifest,
payload, or app id can claim one.

## Session classes

| Class | Which session | How it is designated |
|---|---|---|
| **Control app** | The product's own lxapp (at most one); it opens at launch when the main surface is an lxapp. | `app.controlAppId` in `lingxia.yaml`. |
| **Control surface** | A Settings screen the host bundles (Terminal Settings). | Opened by the Control app; must be host-bundled. |
| **Standard app** | Guests, downloaded lxapps, anything the user opens. | Default. |

Each class has its own calls. Some calls admit more than one class. The Control app opened as a guest elsewhere is a Standard
app, with the same id and code.

Network and privilege grants (`downloads`, `automation`, `host`) are
separate from class: see [Permissions](../native/permissions.md).

## Am I the Control app?

```ts
if (lx.app.info.role !== 'control') return; // offer nothing that needs it
await lx.control.preferences.appearance.set('dark');
```

`role` is `'control'`, `'controlSurface'` or `'guest'`. `lx.control` is present
for every lxapp and refuses a guest at the call.

## Control-app-only calls

The Control app alone can use `lx.control` for exit, activate, screenshot, update, autostart,
cache, badge, tray, appDisplay, sidebarActions, `terminal.open`, and
`workspace` (open another lxapp or a declared surface into main or an aside, find,
list, collapse, restore, move). `lx.control.update` is the product's update; your
bundle's is `lx.app.update.pending`.

## Shared preferences

The Control app and control surfaces can use `lx.control.preferences` (language,
appearance, contrast). A [plugin](../lxapp/plugins.md#writing-one) page that native code opened
has the language. `lingxia api <member>` lists the callers.

The service env is a native route, not `lx`: `native.serviceEnv.get()` and
`native.serviceEnv.set({ env })` from `@lingxia/native`, for the Control app and
control surfaces. `set` saves `env` for the next launch and exits the app.

Open to every lxapp: everything outside `lx.control`, including the resolved
settings (`lx.app.language`, `lx.app.appearance`), `lx.host.info`, and
`lx.host.notification` / `lx.host.banner`, scoped to the caller for guests.

## Control surfaces

A host-bundled Settings screen (Terminal Settings) gets members of its own that no
other lxapp sees. The Control app opens the screen instead of calling them.

## Refusal

A call from the wrong class rejects with `E_PERMISSION_DENIED`, naming the
admitted class:

```
lx.control.exit is only available in the Control app
```

Do not retry or impersonate; ask the Control app to act. It is never the user
declining (that resolves `status: 'canceled'`) and never a missing capability
(`lx.supports()` answers that).

Native routes express the same classes as their
[`audience`](../native/development.md#route-audience).
