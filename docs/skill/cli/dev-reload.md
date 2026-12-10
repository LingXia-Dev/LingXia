# Auto-reload

`lingxia dev` watches lxapp sources. A save rebuilds that lxapp and reloads
it by app id. A saved `.rs` in the route crate's `src/` regenerates the native
clients and type-checks the pages against them; the running host keeps the old
routes until you run `lingxia dev` again. `lingxia.yaml` and platform projects
are not watched.

## What is watched

- A standalone lxapp: the directory that contains `lxapp.json`.
- A host app: each `resources.bundles[].path` that is a local lxapp, home or
  a bundled guest. A package-only bundle is not watched.
- Not watched: `node_modules`, `dist`, `target`, `.git`, `.lingxia`,
  `test-results`, `.vite`.

A test run pauses the watcher. Saves made during the run rebuild once, when
the run ends. Keep files a test generates outside the watched tree.
[Testing](../lxapp/testing.md).

Saves under `mocks/` reload that lxapp's mocks only.
[Mocks](../lxapp/mock.md).

A saved `theme.json` (the lxapp's) or `themes/<id>.json` (the host's) reaches
the open pages and bars without a rebuild; page state stays. A theme that fails
its contrast check keeps the last good one, and the terminal lists each failing
pair.

## What a save does

An edit that touches only GPU page View code recompiles those pages and swaps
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

`lingxia dev listen` builds an lxapp (not a host project) and reloads it on save
in a host app already installed; nothing is built or installed for the host.
`--help` gives the two forms: `--port` from the app's dev tab makes this the
session the app dials, and without it it joins the running `lingxia dev` host
session.

- `-p` says how the app gets here: android and harmony over USB (the port is
  forwarded), ios over Wi-Fi, macos and windows on loopback. The iOS host must
  be one built on this machine; it dials this Mac by its Bonjour name, so an
  address change needs no rebuild.
- A busy port fails, naming the session holding it.
- Joining refuses an lxapp already in that host's `resources.bundles` (saving
  it already reloads it). It runs `lingxia:prepare` but no companion; build
  output appears in the host session's terminal. Only the same user can join.
- A relaunched app opens the lxapp again; one you closed stays closed; a save
  the app missed while away reloads when it reconnects.
- `lxdev` run in this lxapp's directory reaches that host session, and `lxdev test` there tests
  this lxapp whatever is in front.
- Ctrl+C closes this lxapp and drops its watch; a host session this command did
  not start stays. A new `listen` closes the lxapp of the one it replaces. Do not
  pass `--background`.
