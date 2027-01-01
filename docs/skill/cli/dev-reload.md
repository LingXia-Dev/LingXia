# Auto-reload

`lingxia dev` watches lxapp sources. A save rebuilds that lxapp and reloads
it by app id. A saved `.rs` in the route crate's `src/` regenerates the native
clients and type-checks the pages against them; the running host keeps the old
routes until you run `lingxia dev` again. Restart for platform changes or edits
to `lingxia.yaml` other than the theme id.

## What is watched

- A standalone lxapp: the directory that contains `lxapp.json`.
- A host app: each `resources.bundles[].path` that is a local lxapp, home or
  a bundled guest. A package-only bundle is not watched.
- Source scans skip `node_modules`, `dist`, `target`, `.git`, `.lingxia`,
  `test-results`, `.vite`.

A test run pauses the watcher. Saves made during the run rebuild once, when
the run ends. Keep files a test generates outside the watched tree.
[Testing](../lxapp/testing.md).

Saves under `mocks/` reload that lxapp's mocks only.
[Mocks](../lxapp/mock.md).

Save `theme.json`, the host theme or a file either extends to update open pages
and bars without a rebuild. Page state stays. Theme changes go out first.
In an lxapp, `lingxia dev` and `lingxia theme preview` watch the template's
host theme if supplied, otherwise the enclosing project's `themes/` and
`theme:` id. `lingxia dev --host-theme FILE` takes precedence.

Deleting `theme.json` restores the host theme. With no `theme:` id, deleting
the last host theme restores the default. A broken theme keeps the last good
one. The terminal lists failing pairs. Page edits still swap, but rebuilding
an lxapp waits for its own theme to pass. An app that was away takes the
theme when it connects.

## What a save does

An edit that touches only the View code of View pages recompiles those pages and swaps
them into the running app, keeping page and Logic state; a page that fails to
compile, load or render keeps running and shows why. Without `--release`, an edit that touches only WebView
page View code rebuilds those pages and reloads just their documents: Logic
and its `data` stay, other pages are untouched, `onReady` runs again and
`onLoad` does not. Anything else follows the rest of this section.

The session rebuilds that lxapp with its `--release` into its own directory
(`.lingxia/dev/sessions/<id>/`, printed at start); `dist/` is written only by
`lingxia build`. Then it restarts that app id. The instance has to still be in the runtime. It does
not have to be the one on screen.

- A guest that is not open stays closed. The build loads the next time it
  opens.
- Home that is not active still reopens.
- An app id the dev server does not publish keeps the source it already
  opened from. Home with no manifest is an error.

What restarts: [lifecycle](../lxapp/lifecycle.md) (a dev reload keeps the
window and starts Logic again).

## Develop on a device

In a standalone lxapp (`lxapp.json`, no `lingxia.yaml`), `lingxia dev` starts the
desktop Runner; `lingxia dev -p android|ios|harmony` pushes the lxapp to an
installed mobile dev host and reloads on save (pairing first if needed);
`lingxia dev --session <name>` attaches to a running host session.

- No host app of your own: every CLI release at
  <https://github.com/LingXia-Dev/LingXia/releases> carries the LingXia dev app
  for arm64 phones. Install the one of your CLI's version once with
  `lingxia device install --artifact <file>`:
  `lingxia-dev-<version>-android-arm64.apk`, or on a Mac
  `lingxia-dev-<version>-ios-arm64.ipa`, which is signed with your own Apple
  account (`lingxia account login apple -m password`).
- `lingxia-dev-<version>-macos-arm64.zip` and `-windows-x64.zip` there are the same showcase
  to open and look at on a desktop. They join no dev session: your own lxapp runs in the Runner.
- A busy port fails, naming the session holding it.
- `--session` refuses an lxapp already in that host's `resources.bundles` (saving
  it already reloads it). It runs `lingxia:prepare` but no companion; build
  output appears in the host session's terminal. Only the same user can join.
- A relaunched app opens the lxapp again; one you closed stays closed; a save
  the app missed while away reloads when it reconnects.
- `lxdev` run in this lxapp's directory reaches that session, and `lxdev test`
  there tests this lxapp whatever is in front.
- Ctrl+C closes this lxapp and drops its watch; a host session attached via
  `--session` stays running.
