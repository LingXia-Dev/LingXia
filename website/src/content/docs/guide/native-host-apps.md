---
title: Set up a host
description: Create the native app around your lxapp, choose what it may use, lay out its windows and add native code.
---

A host is the native app people install. LingXia generates the Xcode, Gradle and other projects for you, and you steer them from one file: `lingxia.yaml`.

## Create one

```bash
lingxia new my-app -t native-app -p ios,macos --package-id com.example.myapp -y
cd my-app
lingxia dev -p macos
```

List any of `android`, `ios`, `macos`, `harmony` and `windows` after `-p`, or write `-p all`. `lingxia doctor -p ios` tells you what your computer still needs.

```text
my-app/
├── lingxia.yaml    name, ids, permissions, windows
├── lxapp/          your lxapp: the same kind of project as before
├── native/         the host's Rust code; add your own here
└── ios/ macos/     one folder per platform
```

Already have an lxapp? Copy it into `lxapp/`, and see that its `appId` matches the one in `lingxia.yaml`.

## Say what the app may use

Some features have to be switched on before the build includes them:

```yaml
capabilities:
  notifications: true   # local and push notifications
  webview: true         # web pages inside your pages
  browser: true         # the in-app browser; needs webview
  terminal: true        # a terminal, on macOS and Windows
  autostart: true       # an "open at login" setting
```

The camera, the microphone and location are not here: the system asks the person the first time you use them. Your editor completes `lingxia.yaml` and marks typos, and the build refuses keys it does not know.

## Lay out the window

On a phone your lxapp fills the screen. On a desktop there is room for more, such as an assistant at the side or a terminal below. List what to show together in `surfaces:`, and LingXia finds a place for it. Every lxapp named here must also be in [`resources.bundles`](../what-you-build/#one-app-that-opens-others).

```yaml
surfaces:
  - lxapp: my-home
    role: main          # the main content
    launch: true

  - lxapp: assistant
    role: aside         # beside it, when there is room
    edge: end
    size: { width: 320 }

  - native: terminal
    role: aside
    edge: bottom
    platforms: [macos, windows]
```

| Screen | What people see |
|---|---|
| Wide window | A full sidebar, with asides next to the main content |
| Medium window | The sidebar shrinks to icons, and one aside stays |
| Narrow window | Asides open over the main content |
| Tablet, open foldable | Tabs in a floating bar or at the edge, and an aside takes half |
| Phone | The main content fills the screen with tabs below, and an aside opens over it |

There is a third role, `float`, for a small window that opens from the menu bar or the tray.

## Add native code

When `lx` has no call for what you need, write it in Rust, in `native/`:

```rust
#[derive(serde::Deserialize)]
struct ExportInput {
    title: String,
}

#[lingxia::native("notes.export")]
async fn export(
    app: std::sync::Arc<lingxia::LxApp>,
    input: ExportInput,
) -> lingxia::Result<String> {
    let path = lingxia::app::state_file_for(&app, &format!("{}.md", input.title))?;
    // … write the file …
    Ok(path.to_string_lossy().into_owned())
}
```

The build writes a typed client, so Logic calls it like any function:

```ts
import { native } from '@lingxia/native';

const path = await native.notes.export({ title: 'Packing list' });
```

Call it from Logic, and give the page what it needs through `data`. To use the same code in several hosts, put it in a crate (a Rust package) of its own and let each host depend on it.

## Special kinds of host

- **A terminal or browser as the main screen**, on macOS and Windows: `lingxia new my-terminal -t native-app --main terminal -y`.
- **No JavaScript Logic**, with all logic in Rust: add `--no-app-service`.
- **Built-in browser pages** (start page, history, downloads): LingXia supplies the browser, and you supply these pages as an lxapp under `browser.webui`.

## Good to know

- Change `lingxia.yaml`, never the `app.json` and `ui.json` made from it.
- Saving your lxapp's files updates the running app. After a change to `lingxia.yaml` or to Rust, start `lingxia dev` again.
- Outside a dev session, only `https` and `wss` addresses work.

## Next

[Ship it](../ship/) turns the project into something people can install.
