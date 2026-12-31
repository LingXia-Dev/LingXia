---
title: The Control app
description: Which lxapp may change the product as a whole, and how the others are kept to themselves.
---

One host can run many lxapps. Some you wrote, others may come from partners. If any of them could quit the app or change its theme, you would no longer be in charge of your own product.

So LingXia gives that right to one of them: the **Control app**. It is usually your home screen.

## Choose it

`lingxia new` sets it up. In `lingxia.yaml`:

```yaml
app:
  controlAppId: my-home
```

The same id stands in the lxapp's `lxapp.json` and under `resources.bundles`.

## What it can do

Everything under `lx.control` acts on the whole product:

| To | Use |
|---|---|
| Change language, appearance or theme | `lx.control.preferences` |
| Quit, bring to front, take a screenshot | `lx.control.exit()`, `activate()`, `screenshot()` |
| Show a badge or a tray icon | `lx.control.badge`, `lx.control.tray` |
| Open lxapps beside each other | `lx.control.workspace` |
| Fill the desktop sidebar | `lx.control.sidebarActions` |
| Update the app, clear its cache, open at login | `lx.control.update`, `cache`, `autostart` |

```ts
if (lx.app.info.role === 'control') {
  await lx.control.preferences.appearance.set('dark');
}
```

Every other lxapp can still read the language and the appearance, open its own pages and use the device. It just cannot decide for the product.

## When a call is refused

Any other lxapp that calls `lx.control` gets `E_PERMISSION_DENIED`:

```text
lx.control.exit is only available in the Control app
```

It is not a bug and trying again does not help. Check `lx.app.info.role` first, and leave out buttons that cannot work.

## Good to know

- **The role belongs to how an lxapp was opened, not to its id.** Your own home app, opened a second time like any other lxapp, is a *guest*: an lxapp without these rights.
- **Settings screens can have some of these rights.** A settings lxapp that ships in the host, such as the terminal's settings, is a *control surface*: it may change preferences, but not quit the app.
- **A desktop host can do without a Control app**, for example one whose main screen is a terminal.
- **By default, every lxapp may reach any public server.** Before you let in lxapps from others, list the servers each may use under its entry in `resources.bundles`, or decide in the host's code. Automation and saving to the system Downloads folder work the other way round: no lxapp has them until the host's code grants them.
