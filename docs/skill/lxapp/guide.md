# Lxapp pages

How to write lxapp pages: layout, Logic, `defineApp`, navigation and page chrome. A page is
a View page by default ([authoring](./view/authoring.md)), or React or HTML in a WebView
([WebView pages](./webview/guide.md)). One kind per lxapp.

**Which one when** (View page names; React pages: [WebView pages](./webview/guide.md)):

| Need | Use |
| --- | --- |
| State Logic reads or keeps | `data`; change it with `page.update(d => …)`, or `page.set({ key })` for whole keys |
| State only one piece of UI shows (a draft, an open menu) | `useLocal` in the View |
| State several pages show (session, cart) | `defineStore`, changed with its `set`/`update`; a page shows it with `follow: { key: store.pick(…) }` |
| A wait or repeat only the UI shows (a "Copied" flash, a debounce) | `useTimer` / `useEvery` in the View |
| A wait or poll Logic keeps the result of | `page.after(ms, fn)` / `page.every(ms, fn)` in Logic (each returns `{ cancel() }`) |
| Call Logic from a handler | the action itself (`onClick={actions.refresh}`); add `useAction` to show its `status`/`error` |
| Load when the component first renders, again when params change | `useRead(actions.x, { params })` |
| Progress or streamed output | an `async *` action, with `useAction` (or `useRead` to start it from render) |
| A long-lived two-way line | a channel action, with `useChannel` |
| Go to another page | `<link to={{ page, params }}>` in the View; `lx.nav.go` in Logic when it decides |

## Project files

`lingxia new` writes the layout ([Step 0](../SKILL.md#0c-scaffold-and-read-the-result)). Every directory
under `pages/` with an `index.tsx` (`index.html` for an HTML page) is a page, named by the directory; nothing
registers it. It holds `index.ts` (Logic); the View exports the page config. A directory without
one only groups pages (`pages/spec/flex/` is page `flex`), so names must be unique across groups. `lxapp.ts` holds [`defineApp`](#defineapp). Modules go in `logic/` (Logic only),
`components/` (View only) or `shared/` (types and pure functions both sides import); `lingxia check` reports an
import across them, since the imported code would ship in the wrong bundle.
`lingxia ui scaffold <pattern> <page>` adds a whole View page with its tests and catalogue keys ([`lingxia ui`](../cli/lingxia.md#lingxia-api-and-lingxia-ui)).

- `lxapp.json` — `appId`, `appName`, `version`, `minRuntime`, and optional
  `languages` ([Product settings](./core.md#product-settings)) and `entry`. The first page is `entry`,
  else the first tab, else `home`; with several pages and none of these, the build asks for `entry`. `appName`
  is only a fallback; the app registry's name wins. It declares no network
  hosts or privileges: those are [host grants](../native/permissions.md),
  unrestricted by default. The scaffold's `$schema` line gives editors completion; keep it.
- `minRuntime` — the lowest host SDK line (major.minor; patch is ignored)
  that may open the package; `lingxia new` writes it and `lingxia upgrade`
  raises it. The CLI builds only for lines from its supported floor up to
  its own, and names the CLI to use otherwise. A host below that line refuses the
  package with `reason: 'hostUpgradeRequired'`; ask the user to update the host app.
- `lxapp.config.ts` — optional build config (view tooling, aliases, `staticDirs`); omit it when empty.

### Static assets

`public/` and `assets/` are copied to `dist/` as-is. Declare others in
`staticDirs`; each must exist, and paths are preserved
(`view/info-panel.js` → `dist/view/info-panel.js`). Nothing is discovered by
scanning sources.

```ts
export default {
  staticDirs: ['public', 'view', 'assets'],
};
```

### Build

- `lingxia build` builds into `dist/`; `lingxia package` builds a release and
  produces the publish archive.
- Type errors and View authoring problems (a View reaching for `lx.*`, calling
  an action its page never defined) fail the build. Performance, control and
  style findings are warnings: the artifact is written, the code is still wrong.

## Logic — `definePage`

A page's Logic file default-exports `definePage(...)`; it and `lx` come from `@lingxia/logic`.

```ts
// pages/order/index.ts
import { definePage, lx, type } from '@lingxia/logic';

export default definePage({
  params: type<{ id: string }>(),                // what onLoad receives
  result: type<{ status: 'open' | 'done' }>(),   // what close(value) returns to the opener
  data: { order: null as Order | null, saving: false },
  setup: page => ({                              // once per instance; hooks and actions
    async onLoad({ id }) {
      const res = await fetch(`/orders/${id}`, { signal: page.signal });
      const order = (await res.json()) as Order;
      page.update(d => { d.order = order; });
    },
    actions: {                                   // everything the View may call
      async markDone() {
        page.update(d => { d.saving = true; });
        await fetch(`/orders/${page.params.id}/done`, { method: 'POST', signal: page.signal });
        await page.close({ status: 'done' });
      },
    },
  }),
});
```

- `params`, `result`, `messages`, `data`, [`follow`](#defineapp), and `setup` or `actions` are all optional; `definePage({ data })` is a static page.
- Navigation checks `params` against the declaration; a page that declares none is opened without any. A page opened from outside (an App Link, a notification) declares `type<PageParams>()` or all-optional strings and parses them in `onLoad`.
- `messages: type<{ in: A; out: B }>()` types the line to the opener: the
  opener's handle sends `A` and receives `B`, `page.opener` the reverse.
  Messages sent before the other side's first `onMessage` wait for it.
- `setup(page)` is the form for lifecycle hooks and per-instance state: it runs once per instance, before `onLoad`, and is synchronous. Per-instance state lives in its closure, never in module scope.
- `actions: page => ({ … })` is the short form for a page with only actions; it also runs once per instance. Giving it beside `setup` is a type error and throws.
- It returns lifecycle hooks under their names and `actions`, nothing else: a function beside `actions` or a hook a case away (`onUnLoad`) is a type error and throws.
- Actions take zero or one JSON argument and are Promises to the View. An `async *` action is a stream ([bridge](./bridge.md)).

| `page.` | Description |
| --- | --- |
| `data` | Current state, deep-readonly. |
| `update(d => { d.count += 1; })` | Edit data through a draft. `page.data` changes at once; the View gets the changes once per turn. The recipe is synchronous and returns nothing: `await` first, then update. Throws inside another `update`; ignored after unload. |
| `set({ saving: false })` | Replace whole keys; same timing and rules as `update`. |
| `await flush()` | Resolves once every update so far reached the View; rejects if the page unloads first or a write was discarded. |
| `params`, `name` | This instance's params, its page name. |
| `visible` | `Live<boolean>` of `onShow`/`onHide`; already `true` in `setup` for a page that opens showing. |
| `focused` | `Live<boolean>`: visible and its window holds input focus. Re-check an open file's `stat()` when it turns `true`. |
| `signal` | `AbortSignal` aborted as the page unloads, before `onUnload`. Pass it to work the page starts: `fetch(url, { signal: page.signal })`. |
| `setResult(value)` / `close(value?)` | Return a JSON result to the opener. `close` also leaves: a pushed page goes back (top page only), a surface page closes its surface; it throws for a root or tab page. The opener reads it from the handle's `result` (`lx.nav.open({ page })`): `{ status: 'ok', value }`, or `{ status: 'canceled', reason }` when the page left without one. It settles when the page is closed: a `setResult` in `onUnload` is ignored. |
| `opener`, `surface` | The page that opened this one, or this page's surface; absent otherwise. |
| `after`, `every` | Page timers: [Subscriptions](#subscriptions). |
| `navigationBar`, `orientation`, `refresh()` | [Navigation bar](#navigation-bar) and its [updates](#runtime-updates); `refresh()` runs [`onRefresh`](#lifecycle). |
| `sensors` | Tilt, heading, acceleration, turning rate, shakes: [Sensors](./sensors.md) |
| `env`, `video(id)` | Size class for Logic ([Adaptive UI](./adaptive-ui.md#logic-and-webview-pages)); a View page's video by its `<video id>` ([Video](./view/gpu.md#video)). |

### Lifecycle

Order across `App` and `Page`, and what each navigation fires: [Lifecycle](./lifecycle.md).

| Hook | When it fires |
| --- | --- |
| `onLoad(params)` | Entering the page, with its params: each value keeps the JSON type it was passed with (`{ count: 3 }` arrives as `3`); validate what arrives from outside (an app link): it is usually strings. Non-string values are limited to 8 KB. |
| `onParams(params)` | Params given to this open page, by a tab switch or a `reuse` with `params`, also when they are the ones it has: the person may have moved on inside the page. A notification or link reaches it only on a tab, or with the params the page already has; with others it opens a new page on top ([one page for all](./lifecycle.md#navigation)). The first params go to `onLoad` only. |
| `onShow()` | Becoming visible, on entry and every return. |
| `onReady()` | The document finished rendering, after the first `onShow`. |
| `onHide()` | Another page over it, or its lxapp left the screen: background, a switch to another main, a close, a collapsed desktop aside. A float, a sheet or a host's cover over it is no `onHide`. |
| `onUnload()` | Left the stack (`lx.nav.back`, a replace, a tab switch that drops it, `lx.nav.reset`). |
| `onRefresh()` | Pull to refresh or `refresh()`; needs `pullToRefresh: true` in the View's `config` ([details](./lifecycle.md#two-layers)). |

- **Leaving unloads.** Entering again starts a fresh instance: `data` is back
  to its defaults and the View is a new document. Keep what must survive in
  `lx.storage` or a shared module / `defineStore`.
- **Hidden keeps state.** A covered or backgrounded page keeps `data`.
- Replacing the current page with its own route keeps the instance and calls
  `onLoad` again.
- Every push is its own instance, so `detail {id: 1} → detail {id: 2}`
  stacks. Tab pages are singletons. Refusals carry `error.reason`:
  `'tabAlreadyOpen'` (a tab already on the stack) or `'stackFull'` (ten pages).
- `await lx.nav.back()` pops one; `lx.nav.back(2)` pops more, stopping at the root.

### What resets

Module scope is evaluated once per app session and shared by every live
instance of the page; `setup`'s closure belongs to one instance:

| State | Container | Lifetime |
| --- | --- | --- |
| One entry (form input, timers, request handles) | `data`, or a `let` in `setup` | The page instance |
| Every instance of the page (constants, caches) | Module scope | Until the lxapp restarts |
| What several pages show (session, cart) | `defineStore`, read with `follow` | Until the lxapp restarts, or persisted |
| Must survive restarts | `lx.storage` (JSON values; key types in `LxStorageSchema`, below; an unencrypted plain file; credentials and sign-in belong to the host app, on the native side) | Persistent |

Type `lx.storage` keys in a file that imports `@lingxia/logic` (in a bare `.d.ts` the block replaces the package):
`import type {} from '@lingxia/logic'; declare module '@lingxia/logic' { interface LxStorageSchema { lastTab: string } }`.

Never keep per-entry state in module scope.

### Types for the View

| View | Page data and actions | Text | Why |
| --- | --- | --- | --- |
| View page (`index.tsx` exporting `render`) | `import type { View } from './$types'` ([authoring](./view/authoring.md)) | `t(key)` from `@lingxia/view` | The build writes `$types` from the page's Logic, so the View never names the Logic module; `render` reruns on every update and language switch, so `t` is a plain call. |
| React WebView | `useView<typeof page>()` | `const t = useText()` from `@lingxia/webview/react` | Hooks re-render the component on an update or a language switch. |
| HTML WebView | `getView<typeof page>()`, redraw in `subscribeView` | `t(key)` from `@lingxia/webview/bridge`, redraw in `subscribeLanguage` | No framework re-renders, so the page subscribes and draws again itself. |

React, HTML and tests (`t.app.page<typeof page>()`) take the page type with `import type page from './index.ts'` (`'../index.ts'` from a folder inside the page); a View may type-import only its own page's Logic.

## Subscriptions

Pass `{ signal: page.signal }` to every `watch` and `on<Event>` a page makes;
it ends with the page. A route can be open more than once, so a subscription
without it leaks once per instance.

```ts
export default definePage({
  data: { online: true },
  setup: page => ({
    onLoad() {
      lx.network.status.watch(info => page.update(d => { d.online = info.connected; }), { signal: page.signal });
    },
  }),
});
```

Work started with `page.signal` needs no teardown; ignore its `AbortError`.

Timers: `page.after(ms, fn)` and `page.every(ms, fn)` end with the page and return `{ cancel() }`. `every` waits
`ms` after each run ends and pauses while the page is hidden (`{ whenHidden: 'run' }` keeps it going);
plain `setTimeout` is for module work that outlives a page.

## `defineApp`

The optional lxapp-wide singleton, in `lxapp.ts` at the lxapp root,
default-exporting `defineApp(...)` from `@lingxia/logic`, created once at boot
and shared by every page:

```ts
// logic/session.ts — app state is a store the App and pages import
import { defineStore } from '@lingxia/logic';
export const session = defineStore(
  { userId: '', theme: 'light' as 'light' | 'dark' },
  { persist: { key: 'session' } },  // or { load, save } for your own keys and migration
);
```

```ts
// lxapp.ts
import { defineApp } from '@lingxia/logic';
import { session } from './logic/session';

export default defineApp({
  async onLaunch() {
    // Once per Logic start. May return the start page.
    const loaded = await session.ready;  // { ok: true } or { ok: false, error }; never rejects
    if (!loaded.ok) console.warn('session not restored', loaded.error);
  },
  onOpen({ page }) {
    // A page, params or a link was asked for; it opens by itself unless this answers another.
    if (page === 'orders' && !session.get().userId) return { page: 'sign-in' };
  },
  // also onShow, onHide, onScreenshot, onError
});
```

```ts
// pages/profile/index.ts
import { session } from '../../logic/session';

export default definePage({
  follow: { userId: session.pick(s => s.userId) },  // data.userId, read-only, current until unload
  actions: {
    signOut() { session.update(d => { d.userId = ''; }); },  // every following page updates
  },
});
```

- `defineStore(initial, { name?, persist? })` holds one JSON value for every page and is itself a `Live`:
  `set` replaces it, `update` changes an object or array in place, `pick(fn)` gives a read-only `Live`;
  `derive([a, b], fn)` (its own export) combines several.
- `follow: { key: live }` puts a store, pick, derive or host `Live` in `data` from the first frame;
  write it through its source, never `page.update`.
- `persist` loads at definition and saves each change, one save at a time with the newest value;
  a change made before the load wins, `saved` reports the last save and `reload()` reads storage again.
  `loaded` is the last load, `null` while one runs: follow
  `derive([store.loaded], l => l === null)` for a loading state instead of awaiting `ready` in `onLoad`.
- `onError(failure)` in `defineApp({})` sees each failure nothing handled (View handlers, page hooks and timers,
  App hooks, store callbacks, module code), one call at a time; it only observes. `failure.source.kind` is
  `viewHandler`, `hook`, `app`, or `callback` (`source.api` names it): every listener and `onSelect` may be
  async, and its throw or rejection lands here, so it needs no `.catch`. A promise nothing awaited or caught reaches it (`kind: 'app'`,
  `hook: null`) only on an engine that tracks rejections: not on iOS or macOS.
- `defineApp` takes the hooks only: any other key throws, and hooks run with `this` undefined.
  There is no `getApp()`. Plain module state is not reactive; share what pages show through a store.
- Hook order across `App` and pages: [Lifecycle](./lifecycle.md).
- There is no `getCurrentPages()`; a page reaches itself through `page`, and
  another page through the handle `lx.nav.open` returned.

## Tab bar and page chrome

Page chrome is the native UI around a View: navigation bar with capsule, tab
bar, appearance. The tab bar is lxapp-internal (`lxapp.json`), unrelated to
host `surfaces`.

### Tab bar

```json
{
  "tabBar": {
    "presentation": "standard",
    "items": [
      { "label": "Home",    "page": "home",    "icon": "public/home.png" },
      { "label": "Profile", "page": "profile", "icon": "public/profile.png" }
    ]
  }
}
```

- 2 to 10 `items`; each `page` is a page's directory name. The first is selected.
- `presentation` says whether the page shows through the bar: `"standard"` (default) is solid,
  `"immersive"` is glass on View pages. On Android and HarmonyOS only the window's size and shape
  decide where the bar stands.
  WebViews end beside a standing bar or above a standard bottom bar. Under an immersive
  bottom bar, pad WebView content with `--lx-page-chrome-bottom-inset`. The keyboard hides the capsule.
- In a `regular` window on an Android or HarmonyOS tablet or unfolded phone the host centres tabs at the bottom when it is tall or square
  and along the leading edge when it is wide. On View pages, `env.insets` includes the bar
  in both presentations. `<page>` keeps content clear. Use `bleed` for a map or cover
  to reach the side edge too; `bleed="bottom"` alone stops beside a standing bar.
- A `standard` iPad bar stays at the bottom. An `immersive` one sits at the top in large windows.
- Bars take the roles of the theme the page renders with (`surface`, `text-muted`, `accent`,
  `line`; [theme](./view/styling-motion.md#theme)); there are no colour keys. An immersive bar
  over a View page draws the selected item in `accent` on a neutral pill and the others in `text`. The desktop sidebar
  is product chrome and takes the host's theme.
- Put frequent destinations first. A phone shows up to five slots, including **More**
  when items overflow. Narrow capsules and larger text can fold items earlier.
- On iOS, tapping the selected tab scrolls a WebView page's document to its top; a scroller
  inside the page does not move.
- `"showOn": ["mobile"]` or `["desktop"]` limits an item to mobile or desktop hosts.
  Each host needs at least two items.
- `label` is a string, or a catalogue key `{ "message": "tab.home" }` ([i18n](./i18n.md)).

### Icons

One icon per item. SVG is a template glyph tinted by the bar's roles; raster
PNG/JPEG/WebP keeps its colours and is centre-cropped to a square. An icon that
fails to load leaves the item its label alone. In
`lxapp.json` `icon` is project-relative (usually `public/`). At runtime it
may also be an `lx://temp`, `lx://usercache`, or `lx://userdata` path; network
URLs, `file:` URLs, `..`, and absolute paths are rejected. Download remote art
first, and re-download `lx://temp` art after each Logic launch:

```ts
const { path } = await lx.network.download(brand.logoUrl).result;
await lx.app.tabBar.update({
  items: { home: { label: brand.shortName, icon: path } },
});
```

Items are keyed by tab page name; `icon: null` restores the declared icon, `badge: true` is a dot.

### Navigating

Rule: `lx.nav.go` is always awaited (returns a `Promise` settling once you've
arrived); `lx.nav.open` always returns a handle synchronously (when you want
the page's `.result`, messages, or a float/window placement).

`lx.nav.go` takes a target naming one destination: `{ page, params? }`,
`{ tab, params? }`, `{ app, page?, params? }`, `{ url }` or `{ declared }` (a surface
`lingxia.yaml` marks `guests: true`). Names come from `lxapp.json`; `params` is checked
against what the page declares. A name from outside (an App Link) narrows with
`lx.nav.isPage(name)`, not a cast. Only `{ page }` takes options; a placement is `lx.nav.open`'s.

```ts
await lx.nav.go({ page: 'order', params: { id } }); // plain navigation (Promise)

const order = lx.nav.open({ page: 'order', params: { id } }); // handle, synchronously
await order.opened;                          // on screen; rejects if it could not open
const r = await order.result;                // { status: 'ok', value } | { status: 'canceled', reason }

await lx.nav.go({ page: 'login' }, { replace: true }); // inherits this page's opener and result
await lx.nav.go({ page: 'cart' }, { reuse: true }); // back to the open cart, or open one
await lx.nav.go({ tab: 'profile' });
await lx.nav.reset({ page: 'home' });        // new stack; discarded pages' results settle canceled; Back on its root leaves the app
await lx.nav.go({ app: 'lingxia-showcase-web', page: 'chat' });
const sheet = lx.nav.open({ app: 'shop' }, { placement: 'sheet' }); // bottom sheet handle
const tab = lx.nav.open({ url }, { placement: 'aside' }); // browser tab handle
await lx.nav.leaveApp();                     // back to the lxapp that opened this one
```

A sheet rises over this app (`size: { height }` `'40%'`–`'90%'`, default `'70%'`; `expandable`,
`dismissible`); the opener keeps running underneath and gets no `onHide`. One sheet at a time:
`(await sheet.closed).reason` is `user`, `api` (`close()`), `replaced` (another lxapp opened)
or `opener`. A sheet has no `show`/`hide`/`focus` (`E_NOT_SUPPORTED`). Phones and the Runner only: on
desktop the app opens as usual and `sheet.placement` is `'main'`.

`reuse` goes to the topmost open instance, closing the pages above it as `back(n)` would. With
none open it is a plain `go` (a replace with `replace: true`); with one open, `replace` is
ignored. It returns no handle.
`lx.nav.current` is a `Live` of the main stack's top page, `{ page, params } | null`.

A page has one current `page.params`: a reuse or tab switch with `params` replaces it and runs
`onParams`; one without keeps it. A tab page cannot replace another page.
Moves run one at a time in the order issued; past 8 waiting, another throws `E_INVALID_STATE`. `{ url }` opens the in-app browser and
does not join the stack; `await lx.openExternal(url)` hands a URL to the system and rejects
`E_NOT_FOUND` (`reason: 'noAppForUrl'`) when no app on the device opens it.
Wherever a `{ url }` page opens, the side panel included, its site asks the user for camera,
microphone or location; on phones the host app must declare that permission, or the site is refused.

`lx.nav.open({ page: 'detail', params }, { placement: 'float' })` returns a `PageSurface`
handle, with `show`/`hide`, `visible` (a `Live<boolean>`), `alive` and `closed` (a promise of
`{ reason }`); the floated page reaches its opener
through `page.opener` and its surface through `surface`.
A press beside a float closes it and does not reach the page; so does an Escape its page has no use
for. On Windows an Escape pressed inside an `<iframe>` stays there; on macOS it closes the float too.
To let people work beside a float, pass `interaction: { dismiss: 'none', closeButton: true }`.
A single `placement` is required: `'window'` where the host has no windows fails `E_NOT_SUPPORTED`,
so pass `['window', 'float']` to fall back and read `handle.placement`. Surface options (`key`,
`size`, `position`, …) need a `placement`; without one, `open` refuses them rather than pushing.
A handle is not a promise: await `.opened`. Its methods can be called at once;
`close()` before `opened` settles stops the open (`opened` rejects `E_ABORT`,
`result` is `canceled`).

A page with unsaved changes holds the user's Back and Home with `useConfirmLeave`
([WebView](./webview/guide.md#leaving-a-page-with-unsaved-changes)); moves the
page makes itself (`lx.nav.go`, `back`, `reset`) are not guarded.

### Navigation bar

A View page writes its own title in the View, `<page title={t('order.title')}>`; Logic changes it
through page data ([Adaptive UI](./adaptive-ui.md#title-bleed-and-folds)). The View's `config` export holds the rest,
which the host applies before Logic runs, and the title of a WebView page:

```tsx
import type { PageConfig } from '@lingxia/view';  // a WebView page: from '@lingxia/webview'

export const config = {
  navigationBar: 'native',            // 'none': the page draws its own header
  homeButton: 'hidden',               // 'hidden': no Home on the bar from the first frame
  title: { message: 'profile.title' }, // or literal text
  orientation: 'portrait',
  pullToRefresh: true,                // setup must return onRefresh
} satisfies PageConfig;
```

An HTML page sets the same fields as `<meta name="lingxia:navigation-bar" content="none">`
(`lingxia:title`, `lingxia:title-message`, `lingxia:orientation`, `lingxia:appearance`,
`lingxia:max-text-scale`, `lingxia:pull-to-refresh`).
The build reads `config` as a literal: write each value out, no variables or spreads. A View `config` edit
applies to the open page in `lingxia dev`.
On a View page the config title shows only until `<page title>` sets one, and again if it is removed.
All fields are optional; `appearance` (`light`, `dark`) pins the page, `maxTextScale` lowers the lxapp's.
`navigationBar: 'none'` draws no native bar; on mobile the capsule stays over the page's header.
`orientation` (`portrait`, `landscape`, `auto`) applies unless the page
calls `page.orientation.lock()`; the lock ends with `unlock()` or when that page
unloads. Unset (or `auto`), the page follows the host app's orientation: leave it
unset unless the page only works one way. Adapt layout to the viewport with `useEnv().viewport` in View pages or CSS `@media (orientation: landscape)` in WebViews.

### Text in several languages

Declare `languages` in `lxapp.json` (the first is the source) and one catalogue per language in
`i18n/<tag>.json`. The View words text with `t(key, args)` from `@lingxia/view`, Logic with
`lx.app.t`; `data` holds keys, never translated text. Tab labels and WebView titles name a key
(`{ "message": "tab.home" }`). The build fails on a missing translation or argument.
Catalogues, overrides, formatting and language choice: [i18n](./i18n.md).

### Runtime updates

`lx.app.tabBar.update()` changes a declared tab bar (it rejects without one);
`page.navigationBar.update()` patches that page's bar, even while another
page is on top (on a View page, not its title: that is `<page title>`). Each call is one
transaction: `null` resets a field, omitted fields stay, an invalid patch
applies nothing.

```ts
await lx.app.tabBar.update({ items: { profile: { label: 'Me', badge: '3' } } });
await lx.app.tabBar.update({ items: { profile: { label: null, badge: null } } });
await lx.app.tabBar.update({ visibility: 'hidden' });   // or 'auto'
await page.navigationBar.update({ title: 'Account' });
await page.navigationBar.update({ title: null, homeButton: 'auto' });
```

### Appearance

Light/dark is a [product setting](./core.md#product-settings). An lxapp whose
UI works in only one scheme declares it in `lxapp.json`:

```json
{ "appearance": "dark" }
```

## Pitfalls

- Mutating `data` in the View; it calls an action and Logic updates.
- Pushing a tab page instead of `lx.nav.go({ tab })`.
- Playing audio from the View instead of Logic: see [Audio](./audio.md).
- Missing `@lingxia/logic`: see [Install typing](./core.md#install-typing).
