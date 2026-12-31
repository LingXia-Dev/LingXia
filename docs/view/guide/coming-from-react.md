# Coming from React

You write the same JSX and think the same way: render from state, and render again when it changes. But there is
no React underneath, and no browser. This chapter shows what to use instead of what you know.

```tsx data={"query":"lamp"}
import { List, useLocal, useRead } from '@lingxia/view';
import type { View } from './$types';

// React: const [query, setQuery] = useState(''); useEffect(() => { fetch(…) }, [query]);
export function render({ data, actions }: View) {
  const query = useLocal(data.query);
  const results = useRead(actions.products, { params: { query: query.value } });
  return (
    <page>
      <view className="p-4 gap-2">
        <input
          type="search"
          bind={query}
          aria-label="Search products"
          placeholder="Search"
          className="border border-line-strong"
        />
        {results.pending && <text className="text-xs text-muted">Searching…</text>}
      </view>
      <List
        items={results.value ?? []}
        getKey={product => product.id}
        renderItem={product => (
          <view className="flex-row justify-between px-4 py-3">
            <text className="text-sm">{product.name}</text>
            <text className="text-sm tabular-nums">{product.price}</text>
          </view>
        )}
      />
    </page>
  );
}
```

There is no `useEffect` that fetches. `useRead` calls an action, and the action is in Logic, where the network is:

```ts
import { definePage } from '@lingxia/logic';

type Product = { id: string; name: string; price: string };
const catalog: Product[] = [{ id: 'p1', name: 'Desk lamp', price: '29.00' }];

export default definePage({
  data: { query: '' },
  actions: {
    async products({ query }: { query: string }) {
      return catalog.filter(product =>
        product.name.toLowerCase().includes(query.toLowerCase()),
      );
    },
  },
});
```

## The four changes that matter

1. **There are no effects.** Loading is `useRead`. Everything else happens in event handlers or in Logic.
2. **`useState` is `useLocal`.** It returns one object: read `.value`, call `.set`.
3. **Only controls can be pressed.** A `<view>` has no `onClick`. Wrap the content in a `<button>`, which has no
   look of its own.
4. **All text is in `<text>`,** and there is no `<div>`. A `<view>` is a flex column.

You do not need `useMemo`, `useCallback` or `memo`. A component runs again only when its props, a value it reads
or the environment changes.

## Elements

| HTML or React | View |
| --- | --- |
| `div` | `<view>`, with `flex-row` or `grid` |
| `p`, `h1`–`h6`, `span` with text | `<text>`; a heading adds `role="heading" aria-level` |
| `span`, `strong`, `em`, `code` in a sentence | `<span>` inside `<text>` |
| `a` | `<link to>` or `<link onClick>` inside `<text>`; around a block, `<button to>` |
| `img` | `<image>` |
| `svg`, icon components | `<vector paths>` |
| `ul`, `ol`, `li` | `<view role="list">`, `role="listitem"` |
| `input`, `textarea` | the same |
| `input type="checkbox"` | `<checkbox>`, `<switch>` |
| radio buttons | `<button role="radio">` in a `role="radiogroup"` |
| `select`, `input type="range"` | `<select>`, `<slider>` |
| `form` | none: state and an action ([Inputs and forms](inputs-and-forms.md)) |
| a scrolling `div` | `<scroll>`, or `<List>` when it is long |
| `video` | `<video>`; `useVideo()` shares a player with a full-screen `<dialog>` |
| `audio` | none: play it in Logic with `lx.audio` and draw the player from its `state` |
| `iframe` | `<webview>`; `useWebView()` shares a page with a `<dialog>` or sheet |
| `canvas` | `<canvas paint paintFrame>`, without `getContext` ([Canvas](canvas.md)) |

Another tag fails the build (`VIEW_TAG`).

## Hooks

| React | View |
| --- | --- |
| `useState`, `useReducer` | `useLocal(initial)` and plain functions; JSON values only |
| `useEffect` with `fetch` | `useRead(action, { params })` |
| `useEffect` with `setInterval` | `useEvery(ms, callback, { enabled })` |
| `setTimeout` in a handler | `const t = useTimer()`, then `t.after(ms, fn)` |
| subscriptions, WebSockets, streamed answers | `useChannel`, or `useAction` and `useRead` on an `async *` action |
| `useContext` | the same, with `createContext`; `useView()` for the page's data, `useEnv()` for dark mode, size and language |
| `useRef` for a value | `useRef(initial)` |
| `useRef` for an element | `const field = useElement()`, `ref={field}`, then `field.focus()` or `field.reveal()` |
| `setSelectionRange`, `setRangeText`, `showPicker` | `useEditor()`: `setSelection`, `replaceRange`, `showPicker` |
| `videoRef.current.play()` | `const player = useVideo()`, `<video player={player}>`, `player.play()` |
| a `keydown` listener for shortcuts | `useKeyCommand('Mod+K', run)`; `keyCaps(key)` to show it |
| a Back listener | `useBackHandler(onBack)` |
| `beforeunload`, router blockers | `useConfirmLeave` |
| `Date.now()` while rendering | `useNow('second')` or `useNow('minute')` |
| `AbortController` in an effect's cleanup | `useAbortSignal()` |
| `navigator.vibrate` | `haptics(kind)` in a handler |

A hook may sit under a condition here, but not in a loop or a `.map` callback (`VIEW_HOOK`). Make each item a
component with a `key`.

## The DOM and the browser

There is no `window`, `document`, `localStorage`, `WebSocket` or `matchMedia` in the View. `setTimeout`,
`requestAnimationFrame` and `fetch` (reading only) exist, but you rarely need them:

| Browser | View |
| --- | --- |
| `fetch` for data, storage, polling | Logic, called through actions, streams and channels |
| timers for the UI | [`useTimer`, `useEvery`](state-and-data.md#wait-or-repeat-usetimer-and-useevery) |
| `matchMedia('(prefers-color-scheme: dark)')` | `env.appearance`, `dark:` |
| `window.innerWidth`, media queries | `env.viewport`, `sm:`, `md:`… |
| `navigator.language`, `Intl` | `env.language`, and `format` from `@lingxia/view` ([RTL and i18n](rtl-and-i18n.md#numbers-dates-and-lists)) |
| `getBoundingClientRect()`, `ResizeObserver` | `useElement()` and its `.box`; or `onLayout` |
| `element.scrollIntoView()` | `handle.reveal()` or `reveal(id)` in a `<scroll>`; `useList().scrollToIndex` for a `<List>` row |
| selectable text | add `select-text` |
| game sound | `AudioContext` |

## Styling

Tailwind classes and `style` are all there is: no CSS files, modules, CSS-in-JS or `<style>`.

- Write complete class names: the build does not see one put together at run time, such as `p-${n}`.
- Join classes with `cx` from `@lingxia/view`, not `clsx`, so that the build can check them. The later class
  wins, so you need no `cn` helper.
- Text styles, `cursor-*` and `select-*` pass down to what is inside. Nothing else does.
- `aria-*`, `peer-*` and most `group-*` prefixes are refused. Decide in TypeScript and choose the class.
- Colors come from a theme with a dark side ([Styling](styling.md)).

## Libraries

React component libraries do not work, since they draw DOM. Plain TypeScript libraries do, if they need no DOM. For ready-made components, use
[Liuli](https://www.npmjs.com/package/@liulidesign/core), LingXia's component library.

## Details

### Handlers and errors

- A handler may go on after an `await`: call the action, then use its answer (`.set`, `focus()`, `reveal`). See
  [after a server error](inputs-and-forms.md#after-a-server-error).
- The handler still sees the `data` of the render that made it. Let the action's result say what happened,
  rather than reading `data` afterwards.
- A handler that throws or rejects fails the page in `lingxia dev` and in tests, so that you notice. A released
  app logs it, as `VIEW_HANDLER: onClick of <button data-testid="save"> rejected: …`, and the page stays.
- If it throws at once, what it had set is dropped. What an async handler set before failing is already on screen
  and stays.
- `run` of `useAction` answers `{ ok: false }` instead of rejecting. A bare `await actions.save(form)` rejects:
  handle it, or it is reported. A cancel (`E_ABORT`) is never reported.
- `render` is synchronous. There is no Suspense, `lazy`, async component, portal or error boundary. A render that
  throws keeps the previous picture ([Diagnostics](diagnostics.md)).

### Hooks compared

- A skipped hook loses its state.
- A hook returns the same object on every render, so you can capture it or pass it on freely. A closure keeps its
  identity while what it captures is unchanged.
- `ref` takes a handle, never `{ current }`, and the handle is never null. A 2D `<canvas>` takes `useCanvas()`, a
  WebGPU one `useElement()`.
- `useRef` keeps its value over a hot update, as with Fast Refresh.
- After a component has left, hook methods do nothing, and a promise they return settles with `E_ABORT`.

### Components and JSX

- A fragment works, except as the page's root (`VIEW_FRAGMENT`) or a `<List>` row.
- A `key` is a string or a number, and `1` equals `'1'`.
- `{count && <x/>}` shows `0` when `count` is `0`, as in React.
- There is no `React.Children`; use `childrenToArray`, `elementType`, `elementKey` and `cloneElement`. The last takes
  only props, and needs `override` to replace a handler.

### Events compared

- `onClick` is on `<button>` and `<link>`, `onChange` on controls.
- There is no bubbling and no `stopPropagation`. `preventDefault()` exists on `onPaste`, `onUndo`, `onRedo`,
  `onCopy`, `onCut`, `onSelectAll`, `onCloseRequest` and an editor's `keys`.
- A click event has `shiftKey`, `altKey`, `metaKey`, `ctrlKey` and `detail` as on the web, and `source` in place of
  `pointerType`. A double click has `detail` 2; there is no `onDoubleClick`.
- A handler that writes a prop back gets the value first: `onOpenChange(open)`, `onSnapIndexChange(index)`. In
  editors it is `onChange(value, event)`, and `event.composing` is true while an input method is composing. Every
  other handler gets an event named after it, such as `SubmitEvent`.
- If `onChange` does not change `value`, React puts the old text back. Here the typed text stays, since Logic may
  still answer. To refuse a change, use `bind`.
- An editor's `keys` hear Backspace, Delete, Left and Right only where the field has nothing left for them, with
  `event.edge` set. Otherwise compare the text in `onChange`, or use `onSelectionChange`.
- `x` and `y` are px inside the element. `pageX` and `pageY` are on the page, like `clientX` and `clientY` on the web, since
  the page itself never scrolls.
- In `onCopy`, `copy(…)` replaces `clipboardData.setData(…)`, and needs no `preventDefault()`.

### Gestures compared

| Web | View |
| --- | --- |
| Pointer Events | `onPointer`, with `pointerId`, `pointerType` and modifier keys; `multiPointer` for every finger; `samples` for `getCoalescedEvents()` |
| `wheel` | `onWheel`, with `deltaX` and `deltaY` |
| `wheel` with `ctrlKey`, `gesturechange` | `onPinch` |
| `touch-action` | `pointerAxis`, and the props themselves |
| swipe and long-press libraries | Liuli's `useGesture`; `pointerHold` underneath |
| pinch-zoom libraries | `usePanZoom` |
| `contextmenu` | `onContextMenu`, also for a long press |
| `focus`, `blur` | `onFocus`, `onBlur` on editors, buttons, links and selects; `relatedId` for `relatedTarget` |
| `scroll` | none: use `scrollEdgeAction`, `onVisibleChange`, anchors and state |

### Styling compared

- The lxapp's one stylesheet, `theme/index.css`, holds only tokens and needs no import.
- There is no block or inline flow: every box is flex or grid ([Layout](layout.md)).
- `data-*` prefixes look at the element's own props. `has-*` covers checked, disabled and focused elements inside,
  and `group-active:` the pressed control around it. Container queries are refused.
- To move a token-based theme over, point its color names at roles in `@theme` (`--color-card:
  var(--color-surface)`) and turn its classes into `@utility` rules
  ([Styling](styling.md#themes-and-tokens)). Two names are roles already: write its soft `bg-accent` as
  `bg-accent-soft`, and its gray `bg-muted` as `bg-surface-sunken`.
- Transitions and animations are classes, with `starting:`, `exit:`, `transition-layout` and `transition-size`
  ([Motion](motion.md)). There are no 3D transforms.
