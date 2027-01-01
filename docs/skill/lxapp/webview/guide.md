# WebView pages

The second path: a View written in React or HTML, rendered in a WebView. Logic, lifecycle,
navigation and the tab bar are the same as for View pages: [Pages](../guide.md).
Pages run as ES2020 (on Android, WebView Chromium 80+); `lxapp.config.ts` `view.target: 'es5'` fails the build.
A host app that bundles WebView pages sets `capabilities.webview: true` in `lingxia.yaml`.

## View

A View is a React component or an HTML module entry. It renders `data`
and calls `actions`; it never mutates `data`.

The page mounts once its first state (the `definePage({ data })` defaults) has
arrived, so `data` is whole from the first render. Declare `definePage` `data`
fields as **required**; use `?:` only for a field filled later.
Never write `actions.foo?.()`. If Logic fails to deliver state, the page shows
a panel naming itself.

| Hook | Returns | Re-renders |
|---|---|---|
| `useView<typeof page>()` | `{ data, actions }` — this page's Logic state and actions | on every update |
| `useEnv()` | the [environment](#environment) | when a field it read changes |
| `useAction(actions.x)` | `{ status, pending, value, error, run, cancel }`; `run(payload?, { signal? })` never rejects: `{ ok, value }` or `{ ok: false, error }`, `E_ABORT` when canceled, superseded or unmounted | per call |
| `useRead(actions.x, { params?, enabled? })` | `{ status, pending, stale, value, error, reload }`; loads on mount and when `params` change; `enabled: false` holds it off | per load |
| `useChannel(actions.x, { params?, onData? })` | a [channel](../bridge.md) | per message without `onData` |
| `useConfirmLeave({ enabled? })` | a [leave guard](#leaving-a-page-with-unsaved-changes) | per request |

Names and shapes are a View page's ([View authoring](../view/authoring.md)): narrow on `status`;
on an `async *` action `useAction`/`useRead` stream ([Bridge](../bridge.md)). A page action takes
`{ signal }` after its payload. Two differences: a resource here is this render's snapshot (in a handler
use `run()`'s outcome, not `save.status`), and the resource hooks also take a native route.
Catalogue text: `useText` ([i18n](../i18n.md)).
Errors are `{ code, message }`.

A page gets no camera or microphone from the browser (`getUserMedia` is refused): capture in Logic
with `lx.pick.media` or [`lx.audio.record`](../audio.md#voice-recording).

`data` is deeply read-only. In a dev session a write throws.
Keep what the user edits as View state and submit it with an action; Logic's
`page.update` brings the result back:

```tsx
const { data, actions } = useView<typeof page>();
const [draft, setDraft] = useState(data.message);
const save = useAction(actions.updateMessage);
<input value={draft} onChange={(e) => setDraft(e.target.value)} />
<button disabled={save.status === 'running'} onClick={() => save.run({ text: draft })}>Save</button>
```

### React

```tsx
// pages/home/index.tsx
import { useEnv, useView } from '@lingxia/webview/react';
import type page from './index.ts';

export default function HomePage() {
  const { data, actions } = useView<typeof page>();
  const { sizeClass } = useEnv();

  return (
    <div data-size-class={sizeClass}>
      <p>Count: {data.count}</p>
      <button onClick={() => actions.increment()}>+1</button>
    </div>
  );
}
```

### HTML

```ts
// pages/home/entry.ts — index.html loads it with <script type="module">
import { getView, pageReady, subscribeView } from '@lingxia/webview';
import type page from './index.ts';

const render = () => draw(getView<typeof page>().data);
document.getElementById('inc-btn')?.addEventListener('click', () => getView<typeof page>().actions.increment());

// Plain HTML has no mount to gate: wait for the first state, then follow it.
void pageReady().then(() => {
  render();
  subscribeView(render);
});
```

`pageReady()` shows a startup fault after 10 seconds and still mounts when
state arrives. Pass `{ timeoutMs }` only when the caller handles rejection.
Read `useView()` during render; pass its actions into helpers.

### Environment

```ts
const { sizeClass, canDock, language, appearance, keyboard, capsule } = useEnv();
```

A View page's `env` fields where a WebView knows them (`hinge` is always `null`),
plus `runner`, `true` in the dev Runner. `getEnv()` / `subscribeEnv(cb)` in
`@lingxia/webview`. A component re-renders only for fields it read, so one reading
`sizeClass` does not re-render while a window is dragged. `<SizeClassScope value>`
overrides `sizeClass` for a pane.

- `sizeClass` (`compact` | `regular`) and `canDock` — how much room:
  [Adaptive UI](../adaptive-ui.md). CSS reads the class as `<html data-size-class>`.
- `language` — the product language narrowed to lxapp.json `languages`; it sets
  `<html lang>` and `<html dir>`. See [Product settings](../core.md#product-settings).
- Geometry is also CSS: [page chrome CSS](#page-chrome-css).

The View has no device facts: what a phone or desktop offers comes from Logic
in `data` ([Adaptive UI](../adaptive-ui.md)).

## Events

Use framework syntax (`onX` in React). A handler can be an
`actions.*` function or a local View function; an `actions.*` handler
forwards what it receives to Logic as its payload.

Navigation is Logic's: a link or row calls an action that runs `lx.nav.go`.

## Text inputs

Use `<input>` / `<textarea>` / `<select>` with web attributes (`onInput`, `enterkeyhint`,
`inputMode`, `maxLength`, `field-sizing: content`). The keyboard never covers a
focused input in normal flow; test `position: fixed` inputs. To pin something
above the soft keyboard, measure it:

```ts
const onResize = () => {
  const h = Math.max(0, Math.round(window.innerHeight - visualViewport.height));
  // h > 0 while the keyboard is up
};
visualViewport?.addEventListener('resize', onResize);
```

Video and audio are plain HTML `<video>` / `<audio>`.

## Leaving a page with unsaved changes

A pushed page can hold itself while it has unsaved changes. When the user
then tries to leave — navigation bar back or home, Android/Harmony system
back, the edge swipe — the page stays and the guard's `leaving` turns to
`'back'` or `'home'`. `leave()` lets the user go (the host then does what they
asked), `stay()` keeps the page. Works without Logic.

```tsx
import { useConfirmLeave } from '@lingxia/webview/react';

const guard = useConfirmLeave({ enabled: dirty });
{guard.leaving && <ConfirmDiscard onDiscard={guard.leave} onKeep={guard.stay} />}
```

`guard.request('back')` asks as the user's back would (a custom back button).
`useBackHandler(onBack, { enabled? })` takes Back alone, as in a View page.

Without a framework, hold while dirty and release when clean:

```ts
import { holdLeaveGuard } from '@lingxia/webview'; // or window.LingXiaBridge.leaveGuard.hold
const release = holdLeaveGuard(({ reason }) => confirmDiscard()); // reason: 'back' | 'home'
release();
```

- Several guards on one page are independent: the page is held while any is
  live, and all must return `true` to leave.
- While a request is being answered, further back/home presses are ignored.
- Not guarded: programmatic navigation (`lx.nav`), tab switches, closing the lxapp from the
  capsule, and the root page (nothing to pop).
- The guard belongs to the current document: a reload, or leaving the stack,
  clears it.

## Appearance

Which scheme applies: [Appearance](../guide.md#appearance).
The runtime sets `color-scheme` and `data-theme="light|dark"` on `<html>`. Key
theme CSS off `[data-theme]`, with a `prefers-color-scheme` fallback for first
paint. The theme's roles are CSS variables from the first paint and follow appearance and contrast:
Always write the page's own background: `background: var(--lx-canvas); color: var(--lx-text);`. A page made
for a float, sheet or drawer writes `var(--lx-surface-overlay)`, for itself and for the cards on it, and
`var(--lx-line-on-overlay)` (`border-line-on-overlay`) for their borders.
App colours are `--lx-app-<name>`. A variable the page declares itself wins over the runtime's.
Tailwind: `@import '@lingxia/webview/tailwind.css';` after `tailwindcss` gives a View page's role
classes (`bg-surface`, `text-muted`, `border-line`, `bg-accent/12`); roles need no `dark:`.
`@import './.lingxia/theme/tokens.css';` adds the theme's type, radius, spacing and motion steps, which
the build writes from `theme.json`.

## Canvas

`<Canvas>` from `@lingxia/webview/react` takes a View page's `<canvas>` props: `paint={(ctx, size) => …}`,
`paintFrame={(ctx, frame) => …}`, `frameRate`, and a ref (`useRef<CanvasHandle>(null)`) with
`draw`/`append`. `ctx` is the View page's `CanvasContext`, so a draw function shared with a View page runs
unchanged: points, roles (`'accent'`, `'chart-1/60'`, `app.*`), `currentColor` default,
`drawImage(src)`, `points`/`rects`/`lines`. It fills its box (give it a height), scales for the
pixel ratio, repaints on resize and appearance change, and pauses `paintFrame` off screen.
HTML pages: `attachCanvas(element, { paint, paintFrame })` from `@lingxia/webview`.
Pointer input is the page's own (`onPointerDown` …); `toImage` does not exist here.

## Page chrome CSS

A `standard` tab bar shortens or narrows the View. For an `immersive` one, and for the
capsule, use the CSS variables; never hard-code platform heights:

```css
.page-scroll {
  padding-bottom: var(--lx-page-chrome-bottom-inset);
}

.floating-action {
  bottom: calc(16px + var(--lx-page-chrome-bottom-inset));
}

/* Apply this only to controls in the capsule's top band, not the whole page. */
.page-header {
  padding-inline-end: var(--lx-page-chrome-capsule-inline-end-inset);
  padding-top: calc(var(--lx-page-chrome-capsule-bottom) + 12px);
}
```

- `--lx-page-chrome-capsule-{top,right,bottom,left,width,height}` are `0px`
  without a capsule. `--lx-page-chrome-top-inset` covers a
  [full-chrome window](../adaptive-ui.md#edge-to-edge-windows).
- In Runner, `env(safe-area-inset-*)` alone does not describe simulated chrome;
  use these variables.
- For JavaScript placement, `window.lxPageChrome.layout` holds the snapshot and
  `lxpagechromechange` reports changes. Logic has no capsule API.

