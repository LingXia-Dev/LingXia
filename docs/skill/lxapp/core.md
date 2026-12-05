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

Keep that in `tsconfig.logic.json`; the View has its own config, and the root
`tsconfig.json` references both. A GPU lxapp extends the CLI's bases instead
([GPU View](./gpu/authoring.md#types-and-build)).

## Finding your way

- Import shapes from the same place: `import type { PickCodeResult } from '@lingxia/logic'`.
- `lx` without the import is a type error that names it; a View never imports it
  (`VIEW_LX` at build), it calls an action. Automation types come from
  `@lingxia/logic/automation`; Logic `lx.automation()` needs the `automation`
  (and, for other apps, `host`) [grant](../native/permissions.md).
- Navigation takes a configured **page name**, never a path. A name computed at
  runtime needs `page as ConfiguredPageName`; another lxapp's page is a plain string.
- Calls live in namespaces by subject (`nav`, `ui`, `app`, `host`, `device`, `media`,
  `audio`, `network`, `pick`, `fs`, `clipboard`, `storage`, `surface`, `shell`); a few sit on
  `lx` itself (`share`, `openFile`, `openExternal`, `supports`). `lx.app.info` is this
  lxapp's id, version, channel and `role`.
- Page-addressed calls live on `page`, not on `lx`: its data, params, signal,
  result, opener and navigation bar ([Page API](./guide.md)).

## Subscriptions and cancellation

- `watch(cb)` delivers the current value, then each change; `on<Event>(cb)`
  delivers events and never replays one. The first `watch` callback can run
  before `watch` returns its unsubscribe.
- A value that changes (appearance, display language, orientation, network
  status) is a `Live<T>`: `get()` now, synchronous; `watch(cb)` to follow it.
- Every subscription returns its unsubscribe and takes `{ signal }`:
  `lx.network.status.watch(cb, { signal: page.signal })` ends with the page.
- A call that waits on the network, a radio or a person takes `signal` instead of
  a timeout (`AbortSignal.timeout(ms)`); abort rejects `E_ABORT`.

## Web globals

Logic runs in Rong, not a browser. `@lingxia/logic/globals` declares what
exists: `fetch`, timers, `URL`, streams, abort signals, `console`. No DOM, no
Node globals, no `WebSocket`. `fetch` follows the host
[network grant](../native/permissions.md).

Consume server-sent events with `Rong.SSE`, not `fetch` (Logic `fetch` hands a
streamed body over in large chunks):

```ts
const events = new (Rong as any).SSE(url, {
  headers: { Authorization: `Bearer ${token}` },
  reconnect: { baseDelayMs: 1000, maxDelayMs: 30000 },
});
for await (const { type, data, id } of events) { /* … */ }
events.close();
```

## Product settings

The product's language and light/dark scheme each have one value and one
writer: the product's Settings screen in the [Control app](../app/control-app.md).
No lxapp keeps its own copy or offers its own picker.

- What this lxapp renders in is on `lx.app`: `language` and `appearance`; every
  lxapp has them. Re-set the strings you hand to native chrome (modals, action
  sheets) when they change.
- `lx.host.languagePreference` / `lx.host.appearancePreference` / `lx.host.contrastPreference`
  are the user's choice (`'auto'` or a value; contrast `'more'` puts View pages in `env.highContrast`) and can be set. Only the Control app may call them;
  elsewhere they reject `E_PERMISSION_DENIED`. A system change under `'auto'`
  moves only the first pair.

## Features and permission

- `lx.supports(key)` answers whether this host has a feature; `true` is not
  permission, which surfaces at the call. Capability members are always
  present: without the feature they reject `E_NOT_SUPPORTED`.
- `E_NOT_SUPPORTED` means this device cannot do it; input it cannot use is
  content: a file that is not the media asked for (`lx.media.videoInfo` on an
  image) rejects `E_INVALID_DATA`.
- Control-app members are not features: ask `lx.app.info.role === 'control'`
  ([Control app](../app/control-app.md)).

## Audio

`lx.audio` plays audio from Logic (`lx.supports('audio')` reports host support;
without it calls fail `E_NOT_SUPPORTED`). A GPU View has no `<audio>`: Logic
plays, the View draws `player.state`. A reusable View component that shows
audio takes that state and the play/pause actions as props.

```ts
// shared/player.ts — no signal: one player for every page
export const player = lx.audio.createPlayer()

// a page: `state` carries everything, position included
definePage({ follow: { audio: player.state }, setup: () => ({ actions: {
  play: () => player.load(tracks, { startIndex: 0, autoplay: true }),
} }) })

const tap = await lx.audio.loadSound('lx://lxapp/assets/tap.wav', { signal: page.signal })
tap.play({ volume: 0.6 })
```

- `load` takes one source, one item, or a list (`startIndex`). Items carry
  `id`, `title`, `artist`, `album`, `artwork` back on `state.item`/`state.queue`.
- Sources: `http(s)` URLs (`string | URL`, host network grant) or
  `lx://lxapp/<path>`, `lx://userdata/…`, `lx://usercache/…`, `lx://temp/…`.
  `{ url, headers, type }` sends headers on Apple, Android, and HarmonyOS; Windows
  rejects headers `E_INVALID_ARG`. Players stream remote sources; a sound
  (`loadSound`, at most 10 MiB) takes the same sources or `{ bytes, type }`,
  and a remote one is fetched once into the host's HTTP cache.
- `player.state` and `lx.audio.route` are `Live`: `get()`, `watch(cb, { signal })`,
  `follow`. `state.positionMs` ticks every `timeUpdateIntervalMs` (250) while
  playing. Events: `onItemChange`, `onError`, `onInterruption`.
- Pass `signal: page.signal` to end a player with its page; without one it
  lives until the lxapp is destroyed. Either way it is foreground only: it
  pauses when the lxapp hides (`onInterruption`, `reason: 'appHidden'`),
  `play()` while hidden rejects `E_INVALID_STATE` (`'audioInterrupted'`), and
  nothing resumes on its own.
- A command replaced by a later one (tap next twice, pause during load)
  rejects `E_ABORT`; ignore it. `play()`/`next()`/`seek()` with nothing loaded
  reject `E_INVALID_STATE` (`'audioNotLoaded'`).
- `focus`: `exclusive` (player default) pauses the user's music and this
  host's other exclusive players, including `<video>`; `duck` lowers others;
  `mix` (sound default) plays alongside and obeys the iOS silent switch.
- `setVolume`/`setMuted`/`setPlaybackRate`/`setRepeat` apply at once and
  return nothing. `output: 'earpiece'` needs
  `lx.supports('audio.output.earpiece')`, else `play()`/`setOutput()` rejects
  `E_NOT_SUPPORTED` (`'audioOutputUnsupported'`).

## Errors

A rejection means the operation failed, never that the user said no.
Dismissable calls (`lx.ui.actionSheet`, every `lx.pick.*`, `lx.clipboard`
reads) resolve a result discriminated on `status`; `lx.ui.confirm` resolves
`false`.

```ts
const scan = await lx.pick.code()
if (scan.status === 'canceled') return                   // the user backed out
lx.ui.toast(scan.value)                    // narrowed: the payload is present
```

Everything an `lx` call throws or rejects with is an `LxError`, argument refusals included
(`E_INVALID_ARG`, named `TypeError`, the argument in `data`); an `lx` call never throws a bare
`TypeError`. `message` is English for a log and is never shown. Show a failure by handing it to the
toast, which words it by `code` in the app's language and shows nothing for `E_ABORT`:

```ts
try {
  await lx.clipboard.writeText(link)
} catch (e) {
  lx.ui.toast(e)                                        // or lx.ui.toast(e, { fallback: "Couldn't copy the link" })
}
```

A View's toaster takes the same: `useToast().show(e, { fallback })` (Liuli). `lx.ui.alert({ error: e })` titles
a dialog with the same words. Branch on `code` (and `reason`) only to act differently:

```ts
import { LxError, lx } from '@lingxia/logic'

try {
  await lx.media.saveToLibrary(path)
} catch (e) {
  if (e instanceof LxError && e.code === 'E_PERMISSION_DENIED') return lx.ui.toast('Allow photo access in Settings')
  lx.ui.toast(e)
}
```

`isLxError(e, 'E_PERMISSION_DENIED')` does the same check for an error from another context or a mock. Where `code` alone
does not say why, `e.reason` does (`'hostUpgradeRequired'`, `'stackFull'`, …): one `LxErrorReason` union, never `data`.

## Logic and native APIs

`lx.*` belongs to Logic. `#[lingxia::native]` routes are called through
`@lingxia/native` from Logic and from a WebView View; a GPU View reaches them
through a Logic action. [Native development](../native/development.md).
