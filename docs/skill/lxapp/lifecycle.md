# Lifecycle

When `defineApp({})` and page hooks fire, in what order, and what each
navigation does to the pages it enters and leaves. Hook signatures are in
[Pages → Lifecycle](./guide.md#lifecycle) and [`defineApp`](./guide.md#defineapp).

## Two layers

`defineApp({})` hooks belong to the lxapp session. Page hooks belong to one
page instance. They advance independently.

- **Every page `onLoad` waits for `App.onLaunch` to settle**, so a page can
  read what an `async onLaunch` set up:

  ```ts
  // logic/session.ts
  import { defineStore } from '@lingxia/logic';
  export const session = defineStore({ userId: '' }, { persist: { key: 'session' } });

  // lxapp.ts
  import { defineApp } from '@lingxia/logic';
  import { session } from './logic/session';

  export default defineApp({
    async onLaunch() {
      await session.ready;  // the stored session is in before any page's onLoad
    },
  });

  // pages/home/index.ts
  import { definePage } from '@lingxia/logic';
  import { session } from '../../logic/session';

  export default definePage({
    follow: { userId: session.pick(s => s.userId) },
    data: { orders: [] as Order[] },
    setup: page => ({
      async onLoad() {
        const res = await fetch(`/users/${page.data.userId}/orders`, { signal: page.signal });
        const orders = (await res.json()) as Order[];
        page.update(d => { d.orders = orders; });
      },
    }),
  });
  ```

  Once chosen, the page can paint its initial `data` while `onLoad` waits.
  A View page marks its loading skeleton `<page aria-busy>`: on a first visit
  the previous page stays on screen for up to 500 ms while it is busy, so data
  that comes fast opens straight on the content.
  An `onLaunch` that never settles leaves every `onLoad` waiting. `App.onShow`
  may run before `onLaunch` has finished ([Cold open](#cold-open)).
- **Page hooks of one page run in order, each awaited.** An `async onLoad`
  settles before that page's `onShow` starts. Different pages do not wait on
  each other.
- **At both levels a request has a hook of its own, and show and hide only say what can be seen.**
  The lxapp hears what is asked in `onOpen`, an open page the params it is given in `onParams`.
  `onParams` may come before or after `onShow`, so each must stand on its own. Params given while
  the page loads wait for `onLoad`, all in order.
- **`page.signal` aborts before `onUnload`.**
- **`onRefresh` holds the indicator until it settles.** A pull and
  `page.refresh()` both run it; return the fetch's promise. There is no stop call.
  Both need `pullToRefresh: true` in the View's `config`, and the two must agree:
  `onRefresh` without it, or it without `onRefresh`, fails the page in a dev build;
  without it `page.refresh()` throws `E_INVALID_STATE`.

## App hooks

**What is asked for opens by itself. `onOpen` hears it first and may answer something else.
`onShow` and `onHide` only say whether a person can see the lxapp, strictly in turn.**

`onShow` and `onHide` receive a `reason`; `onScreenshot` receives nothing:

| What happened | Hook | `reason` |
| --- | --- | --- |
| First open of this session | `onLaunch()`, `onOpen` if something is asked, then `onShow` | `open` |
| Opened again after it was closed, its Logic still alive | The same without `onLaunch` | `open` |
| A page, params or a link asked of it while it is open (App Link, notification tap, `lx.nav.go({ app, page })`) | `onOpen`; `onShow` only if it was out of sight | `switchBack` |
| Desktop: its main left for another main (sidebar, `lx.nav`, a browser tab), or entered again | `onHide` / `onShow` | `switchAway` / `switchBack` |
| Mobile: another lxapp opened over it, or gave the front back | `onHide` / `onShow` | `switchAway` / `switchBack` |
| Closed | `onHide`; if its Logic stays alive, the page in front gets its own first | `close` |
| Host app went to background / came back (desktop: minimized, hidden, on another desktop or behind a locked screen; losing focus is not hiding). Every lxapp on the screen hears it, an aside or a sheet too | `onHide` / `onShow` | `background` / `foreground` |
| Screenshot, where the platform reports it | `onScreenshot` | — |

- **Save on every `onHide`.** Closing an lxapp that is already hidden says nothing more, and one
  nobody saw hears neither hook.
- **A tap that brings the app back** may give `onShow` with `foreground` or `switchBack`, before or
  after `onOpen`. Do not route by the reason.

- **Every page, link or params asked from outside goes to `onOpen({ link, page, params })` first,**
  whether the lxapp was open or not. Return nothing to open it, a target to open that instead
  (`reuse: true` may go with a page), `'handled'` to open nothing. If it throws, nothing asked for
  opens. In a cold open, return the page instead of moving the stack.
  `page` is `null` for a link that names no page of the lxapp's own.

  It does not hear: the icon, the tray, a `page` declared in `lingxia.yaml`, a restart, your own
  `lx.nav.go({ page })`, a tab press, or its own answer. A restart (`lx.app.update.apply()`)
  forgets what was asked.

  An open lxapp comes forward as it is and follows the answer when it comes. Of two requests the
  later one wins: also one answered with `'handled'`, or whose hook failed, cancels an older one
  that still waits.
- **A gate for the whole lxapp (consent, sign-in) stands in two places: the first page and
  `onOpen`.** The first page has to ask by itself: it shows whenever nothing asked for opens, and
  when the lxapp is opened again with its Logic alive no App hook runs. While nobody is signed in,
  it shows the button to the sign-in and nothing private. `onLaunch` may return the page that asks,
  to show it at once.

  ```ts
  const gate = () => (session.get().userId ? undefined : ({ page: 'sign-in' } as const));

  export default defineApp({
    async onLaunch() { await session.ready; return gate(); },
    onOpen({ page, params }) {
      // A product link of the sign-in's own (reset password) has `page: null`: answer it here, first.
      if (page === 'sign-in' || !gate()) return;
      // A request without a page leaves the one that waits.
      return { page: 'sign-in', params: page ? { next: page, nextParams: params } : undefined, reuse: true };
    },
  });
  ```

  The sign-in page declares `params: type<{ next?: string | null; nextParams?: PageParams }>()`;
  `reuse` keeps it one page when a second request comes. When it is done, it goes on:

  ```ts
  const { next, nextParams } = page.params;
  if (next && lx.nav.isPage(next)) await lx.nav.reset({ page: next, params: nextParams });
  else await lx.nav.reset({ page: 'home' });
  ```

- **A page asked of an open lxapp** goes back to that page wherever it stands in the stack when
  its params are the same, else it opens on top; a tab is switched to. Unlike `lx.nav.go` it is
  never refused: with ten pages stacked it takes the place of the top one. Params or a link
  without a page need an `onOpen`; without one nothing reads them.

- **What lies over the lxapp does not hide it.** A host's cover (its sign-in over the whole
  window), a drawer, a float or a sheet sends no `onHide`, to the lxapp or its page: work goes on
  under it, so a session that ended has to stop it itself.

- **Desktop: an lxapp opened as a main behind a minimized window or a host's cover gets `onShow`
  when it can be seen.** Opened by `lxdev` or in a test it gets it at once. `onLaunch` and `onOpen`
  never wait.

- **Desktop: the App's hooks go around its page's.** On every switch, minimize and return
  App `onShow` starts before the page's, and the page's `onHide` before the App's. Phones promise
  no order between the two: set what a page's `onShow` reads in `onLaunch` or a store.

- **What is new comes in front.** An lxapp or declared surface that is new in the main area or the
  side panel brings a window that is on screen in front of other programs; one that shows there
  already leaves the window where it is, and `lx.control.activate()` brings it.
- **An aside does not hide the main.** `lx.control.workspace.open({ app: id }, { placement: 'aside' })`
  opens beside the main, which gets no `onHide`. Collapsing a docked aside is
  a page event, not an App event: the aside lxapp's App hooks stay quiet (see
  Navigation below). A page asked of it while docked opens in the aside.
- **Moving between aside and main does not restart.** Dragging an aside's tab
  onto the sidebar, clicking its Pin, or `lx.control.workspace.open({ app: id }, { placement })` naming
  the other role moves the live lxapp: no `onLaunch`, page stack and state
  kept; the previous main gets `onHide` (`switchAway`). Only iPhone and iPad
  reject moves with `E_NOT_SUPPORTED`. The root main and an app already open in
  the other role return `E_INVALID_STATE` (`rootSurfaceLocked`, `appOpenInOtherRole`).
- **`onLaunch` may pick the start page,** which shows when nothing asked for
  opens: return a page or tab target (local decisions only). Closed and opened again with its
  Logic alive, the lxapp starts at its own first page, and no hook can return to the last one.
- **Logic can start alone**, for control or a plugin page. Without a window, page UI (including location prompts and toasts) fails with `appClosed`. Ask in `onShow`.
  A page picked then may be stale when home opens. Control Logic can still open other lxapps, declared surfaces and URLs.
- **`onLaunch` runs once per Logic start.** Restarts start Logic again:
  - `lx.app.update.apply()` closes the session (`onHide`, `close`) and opens
    a new one: `onLaunch`, `onShow` (`open`), then the initial page's `onLoad`.
  - A dev or code reload, or a device switch in the Runner, keeps the window
    but starts fresh Logic: `onLaunch`, then `onShow` (`open`) if the lxapp is
    on screen. A hidden lxapp gets its `onShow` on the next real show, with the
    `reason` of that show. Open pages replay `onLoad` → `onShow` → `onReady`. A
    closed lxapp cannot be reloaded this way; open it again.

## Cold open

1. The previous main, if any: `App.onHide` (`switchAway`).
2. `App.onLaunch()`, then `App.onOpen` if something is asked. If `onLaunch` throws or is late,
   the declared or initial page remains the start page.
3. `App.onShow` (`open`).
4. First page: `onLoad(params)` → `onShow` → `onReady`.

Back leaves the host at a home start page. From a requested page or an `onOpen` answer it goes home.
At startup, stack moves fail with `E_INVALID_STATE` while `onLaunch` and `onOpen` decide (up to 1.5 s together): return the page instead.
After the decision, moves wait for the first page.
Anything shown over a page brings up the start page at once, as do other lxapps, declared surfaces and URLs.
A late choice opens over it. A toast waits for the first page. `onLoad` still waits for `onLaunch`.

A desktop tray popover can run `onLoad` while hidden. App and page `onShow` wait
for it to appear. The first `onShow` still precedes `onReady`.

On macOS a main with `launch: false` or a guest launch main can show its page before the choice.

Other tab pages may be preloaded but get no hook until first selected.

## Navigation

| Action | Page entered | Page left |
| --- | --- | --- |
| `lx.nav.go({ page })` | New instance: `onLoad` → `onShow` → `onReady` | `onHide`, `data` kept |
| `go(…, { replace: true })` | New instance: `onLoad` → `onShow` → `onReady` | `onUnload` |
| `lx.nav.back` | `onShow` only, `data` kept | Each popped page: `onUnload` |
| `go(…, { reuse: true })`, an instance open | `onParams` if any are given, `onShow` if it was not on top; `data` kept | Each page above it: `onUnload` |
| `go({ tab })`, first visit | `onLoad` → `onShow` → `onReady` | Left tab: `onHide`; pushed pages: `onUnload` |
| `go({ tab })`, later visits | `onParams` if any are given, `onShow` if it was not in front; `data` kept | Same |
| `lx.nav.reset` | New instance: `onLoad` → `onShow` → `onReady` | Every loaded page, tabs included: `onUnload` |
| Page asked of an open lxapp, its params as they are there | As a `reuse` | Each page above it: `onUnload` |
| The same with other params | New instance: `onLoad` → `onShow` → `onReady`. A tab is switched to: as `go({ tab })` | `onHide`, `data` kept |
| Host background / foreground | The same pages return with `onShow` | Every visible page, including surfaces, gets `onHide` after its first `onShow` |
| Desktop aside collapsed / restored (the lxapp is docked as an aside) | `onShow`, `data` kept | `onHide` |

- **`onParams` or a new page.** A notification or link reaches `onParams` only on a tab, or with the
  params the page already has. With others it opens a new page on top. One chat page for all
  conversations: `onOpen({ page, params }) { if (page === 'chat') return { page, params, reuse: true }; }`,
  and load in both `onLoad` and `onParams`.
- **`onReady` fires once per rendered document, not per entry.** A return to a
  kept page gets `onShow` only.
- **WebView pages: a hidden page can lose its WebView without a hook.** Desktop
  hosts may reclaim a hidden lxapp's inactive tab. `data` survives; the next
  show brings `onShow` and a new `onReady`, but no `onLoad`. Do not keep state
  only in the View.
- **Alt+Left on Windows and Backspace on macOS go back a page** where the page offers Back, unless a
  text field has the focus. In a View page they close an open dialog or popover first, and no key
  command can take them; a WebView page keeps them by preventing the key's default.
- **A collapsed aside hides its page.** On desktop the user can collapse the
  aside an lxapp is docked in (the slot control, or Cmd+Option+\ / Ctrl+Alt+\).
  The page it was showing gets `onHide`; restoring the aside with that page
  still current gets `onShow`. Logic, the page and its View stay alive, and
  App `onHide` does not fire, so pause polling or animation in page `onHide`
  and treat "the user left the app" as App `onHide`. Native components on the
  page (video, camera) are paused and resumed with it, as they are for a main
  page. Maximizing an aside over the main fires nothing, for the aside or for
  the main underneath: both keep their frames and stay shown.
- **Surface pages** get `onUnload` on close, with `onHide` first if shown.
  `hide()` keeps the page (only `onHide`); under memory pressure the
  host may unload a hidden one, and its handle closes with `reclaimed`.
