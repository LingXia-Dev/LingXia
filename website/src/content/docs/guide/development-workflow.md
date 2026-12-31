---
title: Day-to-day development
description: What happens when you save, how to try other devices, and how to find out what went wrong.
---

Two commands go through your day:

- **`lingxia dev`** starts your app and keeps it in step with your files.
- **`lxdev`** looks into the running app: its logs, its pages, its tests.

## When you save

Keep `lingxia dev` open in one terminal and edit in your editor.

| You changed | What happens |
|---|---|
| A page's look (`index.tsx`, `components/`) | The page updates in place. Typed text and data stay. |
| `theme.json` | The colours change at once. |
| Logic, `lxapp.json` | The lxapp restarts. |
| `lingxia.yaml`, Rust | Start `lingxia dev` again. |

If you save something broken, the last working page keeps running, and the error appears with its file and line. `lingxia check` lists all errors without starting anything.

## Try other devices

The Runner stands in for phones, foldables, tablets and desktop windows. Its title bar changes the device, turns or folds it, and switches between light and dark. From the terminal you can change language and text size as well:

```bash
lxdev simulate --help
```

For real hardware, connect a phone:

```bash
lingxia dev -p android     # or ios, harmony
```

In a host project this builds and installs your app. In an lxapp project it uses the dev app, which you [install once](../getting-started/#run-it-on-a-phone). Over a cable it connects by itself. Over Wi-Fi, tap `PAIR` in the app the first time and enter the code.

:::tip
The Runner is right for layout and logic. Check the camera, the keyboard, notifications and speed on a real phone.
:::

## When something is wrong

Read the logs first. They bring Logic, View and native messages together:

```bash
lxdev logs -f              # follow
lxdev logs --level error   # only errors
```

Then look at what the page and Logic have:

```bash
lxdev page snapshot        # everything on the page, as text
lxdev network status       # recent requests, and who answered them
lxdev app eval --help      # run a line inside Logic
```

`lxdev page` can also tap, type and take screenshots, which is handy for repeating the same ten steps. Better still, make them [a test](../testing/).

## Work without a server

Put handlers in `mocks/` and let them answer instead of the network. It is the simplest way to see an empty list, a slow reply or an error.

```bash
lingxia dev --mock all     # every request goes to the mocks
lxdev mock none            # back to the real server, without a restart
```

## Two devices at once

Each platform has its own session, so you can run a phone and the Runner side by side. `lxdev status` lists them, and `--session` picks one:

```bash
lxdev --session ios logs -f
```

## Good to know

- `lingxia dev --background` gives you your terminal back. `lingxia dev stop` ends the session.
- Not sure of a command? `lxdev --help`, and `--help` after any of its commands.
