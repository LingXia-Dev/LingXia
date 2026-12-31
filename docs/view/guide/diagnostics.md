# Diagnostics

When something is wrong, the message begins with a code such as `VIEW_PROP` and says where. This chapter
shows where messages appear, what the common ones mean, and how to measure a page that feels slow. Every code
is in [errors](../reference/errors.md).

## When the build fails

`lingxia check` and `lingxia build` list every problem of a page at once, each with its place:

```text
pages/profile/index.tsx: 5 authoring problems
pages/profile/index.tsx:4:7: VIEW_TAG: unsupported tag <div>; use <view>
pages/profile/index.tsx:5:39: VIEW_PROP: onClick is not a property of <text>
pages/profile/index.tsx:4:22: VIEW_CLASS_UNKNOWN: flex-center is not a Tailwind utility
pages/profile/index.tsx:5:23: VIEW_CLASS_ELEMENT: gap-2 does not apply to <text>; layout classes go on the element that holds it
pages/profile/index.tsx:6:25: VIEW_CLASS_ELEMENT: active:p-2: active styles change paint only, not paddingTop, paddingRight, paddingBottom, paddingLeft
```

Most messages say what to use instead. The common codes:

| Code | What to do |
| --- | --- |
| `VIEW_TAG` | Use an element of the language ([elements](../reference/elements.md)) |
| `VIEW_PROP` | The element does not take that prop; the message names the nearest one. Your own component must declare it and pass it on |
| `VIEW_STYLE` | The element does not draw that `style` key |
| `VIEW_CLASS_UNKNOWN` | Not a Tailwind class; often a typing error |
| `VIEW_CLASS_UNSUPPORTED` | A real Tailwind class that cannot be drawn; the message often names another |
| `VIEW_CLASS_ELEMENT` | The class does nothing on this element, or a state such as `active:` would change the layout |
| `VIEW_DOM` | `window`, `document`, `localStorage` or `HTMLElement` do not exist in a View |
| `VIEW_GLOBAL` | A browser global the View lacks, such as `WebSocket` or `crypto`; the message says what to use |
| `VIEW_LX` | Call `lx` in a Logic action, and call the action |
| `VIEW_FRAGMENT` | Put what the page returns inside `<page>` |
| `VIEW_CSS` | The stylesheet has more than tokens, or a page imports two |
| `VIEW_ANIMATION` | An inline `style.animation`, or wrong `@keyframes` ([Motion](motion.md)) |
| `VIEW_BUTTON` | A `<List>`, `<scroll>`, `<dialog>` or popover inside a `<button>`, `<checkbox>` or `<switch>`; put it beside the control ([Interaction](interaction.md)) |

`VIEW_PERF` is a warning and the page still builds. It points out more than 50 rows it can count outside a `<List>`, a partly
transparent or `backdrop-*` layer in every row, or a picture longer than 2048 px or larger than 8 MiB.

## When a page fails while it runs

If a render throws, the last good picture stays on screen. The log says what failed, and in which element and
component, innermost first:

```text
VIEW_KEY: duplicate sibling
  at <view> (pages/profile/index.tsx:3:5)
  at Tags (pages/profile/index.tsx:10:16)
  at <page> (pages/profile/index.tsx:10:10)
```

Read these with `lxdev logs --grep VIEW_`. If the very first render fails there is no picture to keep, so the page
shows a panel with Retry.

Common codes:

| Code | Usual cause |
| --- | --- |
| `VIEW_KEY` | two siblings with one key, or a key that is not a string or number |
| `VIEW_LOCAL` | a value that is not JSON |
| `VIEW_RENDER` | `set` or an action called while rendering |
| `VIEW_CLASS` | a class name put together at run time |
| `VIEW_LIST` | keys, anchors or hooks of list rows |
| `VIEW_INPUT`, `VIEW_CHECK`, `VIEW_SLIDER` | the value or binding of a control |

## When a call to Logic fails

That is a value, not a crash. `useRead`, `useAction`, `useChannel` and `useConfirmLeave` put it in `error`. Show
`errorText(error)` and offer to try again:

```tsx
import { errorText, useRead, type LxError } from '@lingxia/view';
import type { View } from './$types';

function ErrorBanner({
  error,
  onRetry,
}: {
  error: LxError | null;
  onRetry: () => void;
}) {
  if (!error) return null;
  return (
    <view
      role="alert"
      className="flex-row items-center gap-3 p-3 rounded-lg bg-danger-soft"
    >
      <text className="grow text-sm text-danger">{errorText(error)}</text>
      <button
        onClick={onRetry}
        className="rounded-lg bg-danger text-on-danger px-3 py-1"
      >
        Retry
      </button>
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

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  actions: {
    async orders() { return [{ id: 'A-1', total: '12.00' }]; },
  },
});
```

More in [State and data](state-and-data.md#errors-and-stale-data).

## Accessibility warnings

While you develop, the page also logs what the build cannot see, once for each element:

```text
VIEW_A11Y name: a focusable control needs an accessible name: <button> at kit/src/row.tsx:3:5 in Row (pages/home.tsx:9:3)
```

It warns once, too, for text that runs out of its box with nothing to hide it (`VIEW_TEXT_OVERFLOW`).

## When a page feels slow

Turn on the meter with `lxdev page hud on`. It shows the frame time, frames per second, skipped frames and a bar
for each recent frame: green is in time, amber late, red more than two refreshes late. Then scroll or drag.

To measure from code:

```tsx
import { measureFrames, useLocal } from '@lingxia/view';

export function render() {
  const result = useLocal('');
  const measure = async () => {
    const stats = await measureFrames(5000);
    const p95 = stats.frameTimeMs?.p95;
    result.set(
      p95 === undefined
        ? 'no frame times'
        : `p95 ${p95} ms, dropped ${stats.dropped}`,
    );
  };
  return (
    <page className="p-4 gap-3">
      <button
        onClick={measure}
        className="rounded-lg bg-accent-solid text-on-accent-solid px-3 py-2"
      >
        Measure 5 s
      </button>
      <text className="text-sm">{result.value}</text>
    </page>
  );
}
```

## `VIEW_COMPAT`

```text
VIEW_COMPAT: this View bundle needs View contract <abi>/<hash>, but the native host has <abi>/<hash>; build the lxapp and the app with the same LingXia version
```

The page and the app that shows it come from different LingXia versions. Build both with the same one. See
[Limits and compatibility](limits-and-compatibility.md).

## Details

### Build messages

- A page with a problem produces no module, and a build writes nothing until every page passes.
- A problem in a file that several pages share is listed once, under the first. If TypeScript finds the same
  mistake, you see only this message.
- Lines and columns start at 1. A class problem points at the text that holds the class, which may be in
  another file. Props spread from an object are checked too.

### Runtime messages

- In the path of an error, `<tag>` is an element and a bare name is a component.
- Retry renders again in the same session.
- A test that looks for something on a page that never drew fails at once with
  `E_PAGE_FAILED: the page failed before its first frame: VIEW_KEY: …`.
- At debug level each tap logs `VIEW_INPUT: click page=… node=… commit=… current=… reresolved=…`. A tap whose
  handler has gone is logged as a dropped activation.
- `error` is an `LxError`: `{ name, code, message }`, with `reason` and `data` if Logic gave them. Codes from Logic
  come through unchanged.

### Host checks

The host checks every frame again before it draws it. One that it refuses, such as a `sticky` box outside a
scroll (`VIEW_STYLE`), `VIEW_LIMIT` or `VIEW_GRID`, is dropped: the previous frame stays, and the log has the
message.

Code that does not stop is ended with `VIEW_TIMEOUT`, and the page must reload, which clears its local state. Only
processor time on the View's thread counts, so a busy device does not cause it. The message gives the processor
time and the real time used.

### Tests

Tests find elements by the same roles and names a screen reader gets, and by `[data-testid="…"]`,
`aria-label` and tags. Different from a web page:

- A click on something inside a control, such as a checkbox's label, clicks the control.
- A `<List>` row that is not drawn can still be found by its `data-testid`: it is attached but not visible. An
  action scrolls to it. A check of its text waits until it is drawn.
- An action finishes once the page has applied it. If its target disappeared first, it fails with
  `E_ACT_DROPPED`, and the locator tries again until its timeout.

### What is measured

- For every frame: when it was wanted, which screen refresh showed it, the View's working time, and how long
  the touch it answers had waited. It is measured the same way on every platform.
- A frame time is the gap between two frames shown one right after the other, so a page at rest adds none.
  `dropped` counts skipped refreshes, `jank` frame times longer than two.
- The meter also shows p50, p95 and p99, the delay of the last touch, and how soon the last opened page first
  showed. While a finger moves, red dots follow it and green dots mark the frames that showed it. It is not
  part of the page: tests and screen readers do not see it. In a test, use `t.app.hud(true)`.
- `lxdev page frame --window-ms 5000` and `t.app.metrics({ windowMs })` give the same numbers as `pacing`.
