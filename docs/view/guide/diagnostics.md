# Diagnostics

```tsx
import { errorText, useRead, type LxError } from '@lingxia/view';
import type { View } from './$types';

function ErrorBanner({ error, onRetry }: { error: LxError | null; onRetry: () => void }) {
  if (!error) return null;
  return (
    <view role="alert" className="flex-row items-center gap-3 p-3 rounded-lg bg-danger-soft">
      <text className="grow text-sm text-danger">{errorText(error)}</text>
      <button onClick={onRetry} className="rounded-lg bg-danger text-on-danger px-3 py-1">Retry</button>
    </view>
  );
}

export function render({ actions }: View) {
  const orders = useRead(actions.orders);
  return (
    <page className="p-4 gap-3">
      <ErrorBanner error={orders.error} onRetry={() => orders.reload()} />
      {(orders.value ?? []).map(order => (
        <view key={order.id} className="flex-row justify-between">
          <text className="text-sm">{order.id}</text>
          <text className="text-sm tabular-nums">{order.total}</text>
        </view>
      ))}
    </page>
  );
}
```

Its Logic, `index.ts`:

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  actions: {
    async orders() { return [{ id: 'A-1', total: '12.00' }]; },
  },
});
```

Problems surface in three places: the build, the View runtime, and the host. Each message starts with
a code (`VIEW_…: detail`); the meaning of every code is in [errors](../reference/errors.md).

## Build errors

`lingxia build` and `lingxia check` check every GPU page; a build writes nothing until it passes. It reports all problems of a page at
once, each with its source position, and writes no module for a page that has any:

```text
pages/profile/index.tsx: 5 authoring problems
pages/profile/index.tsx:4:7: VIEW_TAG: unsupported tag <div>; use <view>
pages/profile/index.tsx:5:39: VIEW_PROP: onClick is not a property of <text>
pages/profile/index.tsx:4:22: VIEW_CLASS_UNKNOWN: flex-center is not a Tailwind utility
pages/profile/index.tsx:5:23: VIEW_CLASS_ELEMENT: gap-2 does not apply to <text>; layout classes go on the element that holds it
pages/profile/index.tsx:6:25: VIEW_CLASS_ELEMENT: active:p-2: active styles change paint only, not paddingTop, paddingRight, paddingBottom, paddingLeft
```

A problem in a file several pages share is listed once, under the first of them. Where TypeScript
finds the same mistake, only this message is shown.

| Code | Fix |
| --- | --- |
| `VIEW_TAG` | use an element of the language ([elements](../reference/elements.md)) |
| `VIEW_PROP` | the element or component does not take that prop, and the message names the nearest it does; a component of your own has to declare it and hand it to an element; object spreads are checked too |
| `VIEW_STYLE` | an inline `style` key the element does not render |
| `VIEW_CLASS_UNKNOWN` | not a Tailwind utility; the message names the nearest supported one when it is close |
| `VIEW_CLASS_UNSUPPORTED` | real Tailwind the renderer cannot draw; the message says what and often what to use instead |
| `VIEW_CLASS_ELEMENT` | a utility on an element that ignores it, a state variant the element never enters, or a state style that changes layout |
| `VIEW_DOM` | `window`, `document`, `localStorage` or `HTMLElement` in View code |
| `VIEW_LX` | `lx` in View code; do the call in a Logic action and call the action |
| `VIEW_FRAGMENT` | the page returns a fragment; put it inside `<page>` |
| `VIEW_CSS` | the stylesheet holds more than tokens, or a page imports two |
| `VIEW_ANIMATION` | an inline `style.animation` or invalid `@keyframes` ([Motion](motion.md)) |
| `VIEW_BUTTON` | a `<List>`, `<scroll>`, `<dialog>` or popover written inside a `<button>`, `<checkbox>` or `<switch>`; put it beside the control ([Interaction](interaction.md)) |

A class problem points at the string literal that holds the class, which may be in another module
(a shared `const` or class map). Line and column are 1-based.

`VIEW_PERF` lines are warnings: the page still builds. They flag more than 50 rows from a literal set
outside `<List>`, a partial `opacity-*` or a `backdrop-*` layer repeated in every row, and a bundled image
longer than 2048 px or larger than 8 MiB.

## Runtime errors

A render that throws fails its frame. The error keeps its code and gains the JSX path it was built from,
innermost first:

```text
VIEW_KEY: duplicate sibling
  at <view> (pages/profile/index.tsx:3:5)
  at Tags (pages/profile/index.tsx:10:16)
  at <page> (pages/profile/index.tsx:10:10)
```

`<tag>` lines are elements, bare names are components. The page keeps showing its last good frame;
the host offers a Retry that renders again in the same session. Read these messages with
`lxdev logs --grep VIEW_`. At debug level every executed tap also logs a
`VIEW_INPUT: click page=… node=… commit=… current=… reresolved=…` line, and a tap whose handler is gone
warns as a dropped activation.

Under `lingxia dev` the running page also logs the accessibility problems the build cannot see, once
each, naming the element and where it was written:

```text
VIEW_A11Y name: a focusable control needs an accessible name: <button> at kit/src/row.tsx:3:5 in Row (pages/home.tsx:9:3)
```

It also warns once for each text that lays out past its box with nothing hiding it (`VIEW_TEXT_OVERFLOW`).

A page whose first render fails has no frame to keep: the host shows its recovery panel, with Retry, in
the page's place as soon as the page is shown. A spec that looks for an element on it fails at once with
that error (`E_PAGE_FAILED: the page failed before its first frame: VIEW_KEY: …`) instead of
waiting for the page to become ready.

Common runtime codes: `VIEW_KEY` (duplicate keys, or a key that is neither a string nor a number), `VIEW_LOCAL` (a value
that is not JSON, or `focus` on an unmounted cell), `VIEW_RENDER` (state changed or an action called during render), `VIEW_CLASS`
(a class name built at runtime), `VIEW_LIST` (keys, anchors, row hooks), `VIEW_INPUT`/`VIEW_CHECK`/
`VIEW_SLIDER` (control values and bindings).

## Resource errors are values

Failed requests, streams, channels and leave guards never throw into render. They set `error` to an
`LxError` (`{ name, code, message }`, with `reason` and `data` when Logic gave them) on the resource, as
in the first example; show it with `errorText(error)`. Codes from Logic (your own, or the framework's)
pass through unchanged.

## Host errors

The host validates every frame again before laying it out. A frame it refuses (`VIEW_STYLE` for a sticky
box outside a scroll, `VIEW_LIMIT`, `VIEW_GRID`, …) is dropped and the previous frame stays on screen, with
the message in the log. View code that runs too long is stopped with `VIEW_TIMEOUT`; the page then needs a
reload, which resets its local state. The budget is CPU time on the View's thread, so a busy machine does
not stop a page; the message gives the CPU and wall time it used.

## Automation

Locators read GPU pages through the same semantics assistive technology uses, with WebView selectors
(`[data-testid="…"]`, `role`, `aria-label`, tags). What differs from a DOM:

- A click on content inside a control (a checkbox's label) clicks the control, as a finger does.
- Rows of a `<List>` that are not drawn still answer a `data-testid` query, as attached but not
  visible; an action scrolls the list to them, and text assertions wait until they draw.
- An action resolves once the page applied it. If its control or option disappeared first, it fails
  with `E_ACT_DROPPED` and the locator retries within its timeout.

## Frame statistics

The renderer records every frame a page shows, the same way on every platform: when the frame was
wanted, the display refresh it showed on, View worker time, and how long the input it shows had
waited. A frame time is the gap between two frames shown back to back, so an idle page adds none.
`dropped` counts skipped display refreshes; `jank` counts frame times over twice the refresh interval.

- `lxdev page hud on` (or `t.app.hud(true)`) draws a HUD over the page: frame time p50/p95/p99,
  FPS derived from them, dropped and jank, the last input-to-present time, the last reveal's
  first present, and a bar per recent frame (green within one refresh, amber, red past two). While a
  finger moves, red dots trail the finger and green dots the frames that showed it. The HUD is not
  page content: no semantics, no hit testing, not seen by locators.
- `lxdev page frame --window-ms 5000` and `t.app.metrics({ windowMs })` read the numbers as
  `pacing`, next to the page's presentation counters.
- In View code, `measureFrames(ms)` resolves after `ms` with the same numbers for that window:

```tsx
import { measureFrames, useLocal } from '@lingxia/view';

export function render() {
  const result = useLocal('');
  const measure = async () => {
    const stats = await measureFrames(5000);
    const p95 = stats.frameTimeMs?.p95;
    result.set(p95 === undefined ? 'no frame times' : `p95 ${p95} ms, dropped ${stats.dropped}`);
  };
  return (
    <page className="p-4 gap-3">
      <button onClick={measure} className="rounded-lg bg-accent-solid text-on-accent-solid px-3 py-2">Measure 5 s</button>
      <text className="text-sm">{result.value}</text>
    </page>
  );
}
```

## `VIEW_COMPAT`

```text
VIEW_COMPAT: this View bundle needs View contract <abi>/<hash>, but the native host has <abi>/<hash>; build the lxapp and the app with the same LingXia version
```

The page was built by another LingXia version than the host app. It is refused before any of it runs;
the user sees "update the app", and a dev build shows the message under it. Build both with the same
LingXia version. See
[Limits and compatibility](limits-and-compatibility.md).
