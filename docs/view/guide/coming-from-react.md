# Coming from React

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
        <input type="search" bind={query} aria-label="Search products" placeholder="Search" className="border border-line-strong" />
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

The network call lives in its Logic, `index.ts`, where `fetch` and `lx` are:

```ts
import { definePage } from '@lingxia/logic';

type Product = { id: string; name: string; price: string };
const catalog: Product[] = [{ id: 'p1', name: 'Desk lamp', price: '29.00' }];

export default definePage({
  data: { query: '' },
  actions: {
    async products({ query }: { query: string }) {
      return catalog.filter(product => product.name.toLowerCase().includes(query.toLowerCase()));
    },
  },
});
```

The syntax is JSX and the model is the same — render from state, re-render on change — but there is
no React and no DOM. This page lists what changes.

## Elements

| HTML / React | View |
| --- | --- |
| `div` | `<view>` (`flex-row`, `grid` as in Tailwind) |
| `p`, `h1`–`h6`, `span` with text | `<text>` (headings add `role="heading" aria-level`) |
| inline `span`, `strong`, `em`, `code` | `<span>` inside `<text>` |
| `a` | `<link to>` / `<link onClick>` inside `<text>`; a block that navigates is `<button to>` |
| `img` | `<image>` |
| `svg`, icon components | `<vector paths>` |
| `ul`/`ol`/`li` | `<view role="list">` / `role="listitem"` |
| `input`, `textarea` | `<input>`, `<textarea>` |
| `input type="checkbox"`, radio buttons, `select`, `input type="range"` | `<checkbox>`/`<switch>`, `<button role="radio">` in a `role="radiogroup"`, `<select>`, `<slider>` |
| `form` | none: state + an action ([Inputs and forms](inputs-and-forms.md)) |
| `video` | `<video>` (`useVideo()` shares a player with a full-screen `<dialog>`) |
| `audio` | none: play it from Logic with `lx.audio` and draw the player from its `state` |
| `iframe` | `<webview>` (`useWebView()` shares a live document with a `<dialog>` or sheet) |
| `canvas` | `<canvas paint paintFrame>` with the web's 2D context, no effect or `getContext`; [Canvas](canvas.md) |
| scrolling `div` | `<scroll>`; long lists `<List>` |

Unknown tags fail the build (`VIEW_TAG`). Text must be inside `<text>`; a bare string becomes one.

## Hooks

| React | View |
| --- | --- |
| `useState` | `useLocal(initial)`; JSON values only |
| Rules of Hooks | a hook may sit under a condition (each call is keyed by its call site; a skipped one drops its state), but not in a loop or `.map` callback (`VIEW_HOOK`): render each item as a keyed component |
| `useEffect` + `fetch` | `useRead(action, { params })` |
| `useEffect` + `setInterval` | `useEvery(ms, callback, { enabled })` |
| `setTimeout` in a handler | `const t = useTimer()`, then `t.after(ms, fn)` |
| `useEffect` subscriptions, WebSockets, streamed responses | `useChannel`; `useAction` or `useRead` on an `async *` action |
| `useContext` | `createContext` and `useContext`, `useView()` for the page data, or `useEnv()` for the environment |
| `useRef` | `useRef(initial)`, React's `{ current }`; a dev hot swap keeps it as Fast Refresh does |
| `ref` | takes a handle from `useElement()`, on an `<input>` or `<textarea>` also `useEditor()`, and on a 2D `<canvas>` `useCanvas()` (a WebGPU one keeps `useElement()`); the handle is never null and is not a `{ current }` box |
| `useRef<HTMLElement>(null)` + `ref.current?.focus()` | `const field = useElement()`, `ref={field}`, then `field.focus()` or `field.reveal()` from a handler |
| `inputRef.current.setSelectionRange(…)`, `setRangeText(…)`, `showPicker()` | `const editor = useEditor()` on an `<input>` or `<textarea>`, then `editor.setSelection`, `editor.replaceRange`, `editor.showPicker()` |
| `useMemo`, `useCallback`, `memo` | not needed: a component re-runs only when its props, the cells it reads or the environment change, and closures keep their identity while what they capture is unchanged |
| a hook's return value, new each render | the same object on every render, its fields live: capture it or pass it as a prop freely |
| `useReducer` | a `useLocal` cell and plain functions |
| `beforeunload` / router blockers | `useConfirmLeave` |
| `Date.now()` in render | `useNow('second')` or `useNow('minute')`, which re-renders when it steps |
| a `keydown` listener for shortcuts | `useKeyCommand('Mod+K', run)`; `keyCaps(key)` to show it |
| `AbortController` aborted in an effect's cleanup | `useAbortSignal()`, aborted when the component unmounts |
| `videoRef.current.play()` | `const player = useVideo()`, `<video player={player}>`, then `player.play()` |
| `onCopy` with `event.clipboardData.setData(…)` | `copy(…)` in `onCopy`; the selected text is replaced without `preventDefault()` |
| `navigator.vibrate` | `haptics(kind)` from a handler |
| a `setState` after unmount (ignored, or a warning) | every hook method is a no-op after unmount, and a Promise it returns settles with `E_ABORT` |
| a Back-button listener | `useBackHandler(onBack)` |

There are no effects and no lifecycle callbacks in the View. Side effects happen in event handlers and
in Logic. A handler may act after an `await` too: await the action, then act on its answer
(`field.focus()`, `.set`, `reveal`); see [after a server error](inputs-and-forms.md#after-a-server-error).
The handler's closure keeps the `data` of the render that made it, so the action must answer for itself
(its result says whether it passed) rather than the handler reading `data` afterwards.
A handler that throws or rejects fails the page in a `lingxia dev` build and under test, so it cannot
be missed; a shipped app logs it with the element and handler (`VIEW_HANDLER: onClick of <button data-testid="save">
rejected: …`) and the page stays. A synchronous throw discards the writes of that turn; an async handler's
writes made before it failed have already been drawn and stay. `useAction`'s `run` answers `{ ok: false }`
instead of rejecting, so the handler handles the failure; a bare `await actions.save(form)` rejects —
handle it or it is reported. A rejection with `E_ABORT` is a cancel and is never reported. `render` is synchronous: no Suspense, `lazy`, async components, portals or error boundaries.
A render that throws keeps the previous frame on screen ([Diagnostics](diagnostics.md)).

## Components and JSX

- Fragments work as in React, except as the page root (`VIEW_FRAGMENT`) or a `<List>` row.
- `key` is a string or a number; `1` and `'1'` are the same key.
- `{count && <x/>}` renders `0` when `count` is `0`, as in React.
- Children are passed through as given; there is no `React.Children`, only `childrenToArray`,
  `elementType`, `elementKey` and `cloneElement` (props only; replacing a handler needs `override`).
- React component libraries do not work: they render DOM. Plain TypeScript libraries do, if they
  avoid DOM and timers.

## Events

- Only controls have handlers: `onClick` on `<button>` and `<link>`, `onChange` on
  controls. There are no `onClick` handlers on containers; wrap the content in a `<button>`.
- `onClick`'s `ClickEvent` has the web's `shiftKey`, `altKey`, `metaKey`, `ctrlKey` and `detail` (2 on a
  double click, so there is no `onDoubleClick`), plus `source` in place of `pointerType`.
- A handler that writes a prop back takes its value first, as in `onOpenChange(open)` and `onSnapIndexChange(index)`. On `<input>` and `<textarea>`, `onChange(value, event)` also tells you when the input method is composing via `event.composing`. Every other handler takes an event object, named for its handler (`onSubmit` gets a `SubmitEvent`, `onLayout` a `LayoutEvent`). There is no bubbling or
  `stopPropagation`; `preventDefault()` exists only on `onPaste`, `onUndo`, `onRedo`, `onCopy`, `onCut`, `onSelectAll`, `onCloseRequest` and an editor's `keys` handlers.
- A `value` that `onChange` does not change resets the field in React; here the field keeps the typing, since a value from Logic may come later. To refuse it, use `bind`.
- React hears every Backspace, Delete, Left and Right in `onKeyDown`; an editor's `keys` hear them only where the field has nothing left for them, with `event.edge` set. For the rest, compare the text in `onChange` or read `onSelectionChange`.
- An event's `x`/`y` are px in the element's content box, not the viewport; `pageX`/`pageY` are the point on the page (the web's `clientX`/`clientY`, since the page never scrolls).
- Pointer Events map to `onPointer` (`pointerId`, `pointerType` and the modifier keys as on the web; `multiPointer` to hear every finger; `getCoalescedEvents()` is `samples`); `wheel` with `ctrlKey` and Safari's `gesturechange` are one `onPinch`; a plain `wheel` listener is `onWheel` (`deltaX`/`deltaY` as on the web); `touch-action` is `pointerAxis` plus the props themselves. Swipe and long-press libraries map to Liuli's `useGesture` (`pointerHold` underneath), pinch-zoom libraries to `usePanZoom`. No scroll-offset events; use `onContextMenu` for long-press/secondary menus, editor `keys`, `onFocus`/`onBlur` (editors, buttons, links, selects; `relatedTarget` is `relatedId`), and `scrollEdgeAction`/`onVisibleChange`, anchors and state.

## Styling

- Tailwind utilities and the `style` prop only. CSS files, CSS modules, CSS-in-JS and `<style>` do not
  exist; the lxapp's one stylesheet, `theme/index.css`, holds theme tokens and reaches every page
  without an import.
- Write complete class names, and join them with `cx` from `@lingxia/view` instead of `clsx`: the build
  checks the classes in its arguments, and cannot see into another helper. Conflicts resolve as
  tailwind-merge does (the later class wins per property and variant), so no `cn` is needed.
- There is no block or inline flow: every box is flexbox or grid, and `display: inline` is not supported.
  Flex items shrink to min-content as in CSS ([Layout](layout.md)).
- There is no stylesheet cascade. Text styles inherit through containers; nothing else inherits.
- `data-*` variants match `data-*` props on the element itself; `has-*` covers checked, disabled and
  focused descendants; `group-active:` follows the enclosing pressed control. `aria-*`, other `group-*`,
  `peer-*` and container queries are refused: compute the condition in TypeScript and choose the class.
- A token-based theme ports by aliasing its color names to roles in `@theme` (`--color-card:
  var(--color-surface)`), its classes become `@utility` rules ([Styling](styling.md#themes-and-tokens)).
  Two names are roles already and cannot be rebound: write its soft `bg-accent` as `bg-accent-soft` and its
  gray `bg-muted` as `bg-surface-sunken`.
- A `<button>` is unstyled, as after Tailwind's preflight: give it its fill, padding and radius.
- Transitions and animations are utilities ([Motion](motion.md)), including `starting:`/`exit:` and
  `transition-layout` and `transition-size`; 3D transforms are not supported.

## The DOM and the browser

The View has no `window`, `document`, `localStorage`, `fetch`, `XMLHttpRequest`, `setTimeout`,
`setInterval`, `requestAnimationFrame` or `matchMedia`, and no measurement APIs such as
`getBoundingClientRect`. Replace them with:

| Browser | View |
| --- | --- |
| `fetch`, storage, polling | Logic, reached through actions, streams and channels |
| `setTimeout`, `setInterval` for the UI (a "Copied" flash, a debounce) | [`useTimer`, `useEvery`](state-and-data.md#usetimer-and-useevery): they start from handlers or render, never from effects |
| `matchMedia('(prefers-color-scheme: dark)')` | `env.appearance`, `dark:` |
| `window.innerWidth`, media queries | `env.viewport`, `sm:`/`md:`/… |
| `navigator.language`, `Intl` formatters | `env.language`; `format` from `@lingxia/view`, which formats in the page's language, time zone and hour cycle ([RTL and i18n](rtl-and-i18n.md#numbers-dates-and-lists)) |
| `getBoundingClientRect()` in a handler | `useElement()`'s `box` |
| an element's size in render (`ResizeObserver`) | `useElement()` with `ref`, read `.box`; or `onLayout` |
| `element.scrollIntoView()` | `handle.reveal()` or `reveal(id)` for a child of a `<scroll>`; `useList().scrollToIndex` for a `<List>` row |
| `user-select: text` by default | text is not selectable until `select-text` |
