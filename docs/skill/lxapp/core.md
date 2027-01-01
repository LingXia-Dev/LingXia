# Logic runtime

What every Logic file (`pages/*/index.ts`, `lxapp.ts`, shared modules) runs
against. Logic imports the runtime from one place:
`import { defineApp, definePage, lx } from '@lingxia/logic'`. The Web profile is
global.

**`@lingxia/logic` is the API reference.** Its declarations are generated from
the runtime: signatures, defaults, platforms, permissions, errors and examples
are on each member's hover. Look one up with `lingxia api lx.<namespace>` (or
`lingxia api <member>`). This page holds only the rules that span members.

## Install typing

The scaffold configures this. For an existing lxapp, match the CLI version:

```bash
npm install @lingxia/logic@<lingxia-version>
```

```json
{
  "compilerOptions": {
    "lib": ["ES2020"],
    "types": ["@lingxia/logic", "@lingxia/logic/globals"]
  }
}
```

A WebView lxapp keeps that in `tsconfig.logic.json`; the View has its own config, and the root
`tsconfig.json` references both. A View lxapp has one `tsconfig.json` listing projects the CLI
generates ([View pages](./view/authoring.md#types-and-build)).

## Finding your way

- Import shapes from the same place: `import type { PickCodeResult } from '@lingxia/logic'`.
- `lx` without the import is a type error that names it; a View never imports it
  (`VIEW_LX` at build), it calls an action. Automation is not on `lx`:
  `import { automation } from '@lingxia/logic/automation'`; its drivers need the
  `automation` (and, for other apps, `host`) [grant](../native/permissions.md).
- Navigation takes a configured **page name**, never a path. A name computed at
  runtime needs `page as ConfiguredPageName`; another lxapp's page is a plain string.
- Calls live in namespaces by subject, a few on `lx` itself; `lingxia api` lists them.
  `lx.app.info` is this lxapp's id, version, channel and `role`.
- Page-addressed calls live on `page`, not on `lx`: its data, params, signal,
  result, opener and navigation bar ([Page API](./guide.md)).

## Subscriptions and cancellation

- `watch(cb)` delivers the current value, then changes. A nested store write
  supersedes outstanding notifications of the previous value. `on<Event>(cb)`
  delivers events and never replays one. The first `watch` callback can run
  before `watch` returns its unsubscribe.
- A value that changes (appearance, display language, orientation, network
  status) is a `Live<T>`: `get()` now, synchronous; `watch(cb)` to follow it.
- Every subscription returns its unsubscribe and takes `{ signal }`:
  `lx.network.status.watch(cb, { signal: page.signal })` ends with the page.
- A call that waits on the network, a radio or a person takes `signal` instead of
  a timeout. `AbortSignal.timeout(ms)` firing rejects `E_TIMEOUT` (`name`
  `'TimeoutError'`), so the toast says so; any other abort rejects `E_ABORT`.
  `cause` is the signal's reason.

## Web globals

Logic runs in Rong, not a browser. `@lingxia/logic/globals` declares what
exists: `fetch`, timers, `URL`, streams, abort signals, `console`. No DOM, no
Node globals; WebSockets are [`lx.network.webSocket`](#websockets). `fetch` follows the host
[network grant](../native/permissions.md).

Consume server-sent events with `lx.network.sse`, not `fetch` (Logic `fetch`
hands a streamed body over in large chunks). It connects on the first read;
`break` closes it. An error status throws `E_NETWORK` at once:

```ts
const stream = lx.network.sse('https://api.example.com/chat', {
  method: 'POST',
  headers: { Authorization: `Bearer ${token}` },
  body: { prompt },                       // sent as JSON
});
for await (const { event, data } of stream) {
  if (event === 'done') break;
  append(data);
}
```

A GET reconnects by default (1 s doubling to 30 s, sending `Last-Event-ID`); any
other method only with `reconnect: true`.

## WebSockets

`await lx.network.webSocket(url, { headers, signal })` resolves once it can
send.

```ts
const socket = await lx.network.webSocket(url, { headers, signal: page.signal })
await socket.send(JSON.stringify({ type: 'hello' }))
for await (const message of socket.messages) page.set({ last: String(message) })
```

- Live speech recognition: [audio.md](./audio.md#live-recognition).
- Keep reading `messages`: past 16 MiB unread the socket stops receiving.
- A close other than 1000 or 1005 throws `E_NETWORK` `'connectionClosed'` with
  the close info in `data`; a lost connection throws `'connectionFailed'` without
  `data`, or `E_TIMEOUT` after `idleTimeoutMs` of silence. A refused handshake carries `data.status`, as `sse` does.
- Leaving the `messages` loop closes the socket.
- No automatic reconnect, and a suspended app loses its sockets though one may
  still read `open`: in `onShow`, close the old one and connect again. `wss` under the host's network grant; `ws` only in dev.

## Product settings

The product's language and light/dark scheme each have one value and one
writer: the product's Settings screen in the [Control app](../app/control-app.md).
No lxapp keeps its own copy or offers its own picker.

- What this lxapp renders in is on `lx.app`: `language` and `appearance`; every
  lxapp has them. Re-set the strings you hand to native chrome (modals, action
  sheets) when they change.
- `lx.control.preferences.language` / `.appearance` / `.contrast`
  are the user's choice (`'auto'` or a value, for the language a BCP-47 tag; contrast `'more'` puts View pages in `env.highContrast`) and can be set. Only the Control app and control surfaces may call them;
  elsewhere they reject `E_PERMISSION_DENIED`. A system change under `'auto'`
  moves only the first pair.
- The same callers use `lx.control.preferences.theme`. Pass only host changes to `set`.
  An lxapp with its own theme keeps it. `get()` returns the saved choice. Keep its name and id in app storage.
  `check(choice)` returns plain `colors` (normal contrast), `settings`, `changed`, `problems` and `warnings`.
  `changed` lists only colors the choice writes itself. A problem's `color` may be the ground, so name the pair.
  `withColor(choice, { color: 'chart-3', look: 'dark' }, value)` copies the choice. Use `null` to remove a change.
  Leave `look` out for both looks: one accent is fitted to each.
  `repair(choice, { keep: { color, look } })` returns `{ theme, moved }` or `undefined`.
  Pass `theme` to `set`. `moved` lists what changed or was taken out as `{ color, look }` or `{ setting }`.
  After an update check `get()` before offering undo. If it fails, offer `set('auto')` to restore the product.
- Leave a color out and it stays the product's. Write `"auto"` and LingXia makes it, as if no
  file named the color in that look. The usual rules for a color named only in the other
  look apply, including for the accent. The six grounds (`canvas`, `surface`, `surface-raised`,
  `surface-sunken`, `surface-overlay`, `shell`) then take a light tint of the accent.
  Use `{ accent: '#0f766e', colors: { '*': 'auto' } }` to reset all built-in colors under `colors`
  in both looks. Named looks beside `'*'` win. The accent, your own colors and their labels stay.
- A [plugin](./plugins.md#writing-one) page that the host's native code opened may set the language too, such as on a first screen before any Settings.

## Features and permission

- `lx.supports(key)` answers whether this host has a feature; a key starts
  with the namespace it guards (`control.tray`, `nav.window`). `true` is not
  permission, which surfaces at the call. Capability members are always
  present: without the feature they reject `E_NOT_SUPPORTED`.
- `E_NOT_SUPPORTED` means this device cannot do it; input it cannot use is
  content: a file that is not the media asked for (`lx.media.videoInfo` on an
  image) rejects `E_INVALID_DATA`.
- Control-app members are not features: ask `lx.app.info.role === 'control'`
  ([Control app](../app/control-app.md)).

## Errors

A rejection means the operation failed, never that the user said no.
Dismissable calls (`lx.ui.actionSheet`, every `lx.pick.*`, `lx.clipboard`
reads, `lx.network.wifi.connect`) resolve a result discriminated on `status`;
`lx.ui.confirm` resolves `false`; a `lx.device.permission.request` prompt left
unanswered resolves `'prompt'` (a prompt the system won't dismiss waits for an answer).

```ts
const scan = await lx.pick.code()
if (scan.status === 'canceled') return                   // the user backed out
lx.ui.toast(scan.value)                    // narrowed: the payload is present
```

Everything an `lx` call throws or rejects with is an `LxError`, argument refusals included
(`E_INVALID_ARG`, the argument in `data`); an `lx` call never throws a bare `TypeError`. Global `fetch` is the Web's: a network failure rejects with a `TypeError` whose `cause` is the `LxError`. Its `name`
is `'LxError'`, or `'AbortError'`/`'TimeoutError'` for `E_ABORT`/`E_TIMEOUT`. `message` is English for a log and is never shown. Show a failure by handing it to the
toast, which words it by `code` in the app's language and shows nothing for `E_ABORT` (a caller's
own cancel; a `signal` timeout is `E_TIMEOUT` and is shown):

```ts
try {
  await lx.clipboard.writeText(link)
} catch (e) {
  lx.ui.toast(e)                                        // or lx.ui.toast(e, { fallback: "Couldn't copy the link" })
}
```

A View's toaster takes the same: `useToast().show(e, { fallback })` (Liuli). `lx.ui.alert(e)` titles
a dialog with the same words. Branch on `code` (and `reason`) only to act differently:

```ts
import { isLxError, lx } from '@lingxia/logic'

try {
  await lx.media.saveToLibrary(path)
} catch (e) {
  if (isLxError(e, 'E_PERMISSION_DENIED')) return lx.ui.toast('Allow photo access in Settings')
  lx.ui.toast(e)
}
```

`E_*` codes are LingXia's; an app's own code (`throw new LxError(message, { code: 'OUT_OF_STOCK' })`)
is upper snake case without `E_`, `BRIDGE_` or `VIEW_`; under `lingxia dev` any other code
makes the `new` throw `E_INVALID_ARG`. Only an `LxError` keeps its code across the bridge. Where `code` alone
does not say why, `e.reason` does (`'hostUpgradeRequired'`, `'stackFull'`, …): one `LxErrorReason` union, never `data`; each reason comes with one code, so `isLxError(e, code)` narrows `e.reason` to that code's reasons.

## Logic and native APIs

`lx.*` belongs to Logic. `#[lingxia::native]` routes are called through
`@lingxia/native` from Logic and from a WebView View; a View page reaches them
through a Logic action. [Native development](../native/development.md).
