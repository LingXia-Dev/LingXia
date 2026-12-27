# State and data

```tsx data={"userId":"u1"}
import { errorText, useLocal, useRead, useAction } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const profile = useRead(actions.profile, { params: { id: data.userId } });
  const draft = useLocal('');
  const summary = useLocal('');
  const summarize = useAction(actions.summarize, { onData: chunk => summary.set(text => text + chunk.token) });
  const save = async () => {
    await actions.rename({ id: data.userId, name: draft.value });
    await profile.reload();
  };
  return (
    <page className="p-4 gap-3">
      {profile.status === 'failed' && <text role="alert" className="text-sm text-danger">{errorText(profile.error)}</text>}
      <text className={profile.stale ? 'text-lg opacity-50' : 'text-lg'}>{profile.value?.name ?? (profile.pending ? 'Loading…' : '')}</text>
      <input bind={draft} aria-label="New name" className="px-3 py-2 rounded-lg border" />
      <button disabled={!draft.value} onClick={save} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Rename</button>
      <button onClick={() => { summary.set(''); summarize.run({ id: data.userId }); }} disabled={summarize.pending} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Summarize</button>
      <text className="text-sm whitespace-pre-wrap">{summary.value}</text>
    </page>
  );
}
```

The View holds no data of its own beyond `useLocal` cells. Everything else comes from Logic: as
`view.data`, as the result of an action, or as messages on a stream or channel.

## Three data hooks

| Hook | Who starts it | Which way data flows | Action shapes |
| --- | --- | --- | --- |
| [`useRead`](#usereadaction--params-enabled-) | the framework, after commit and when `params` change | Logic to View | unary (one result) or `async *` stream (items, then a result) |
| [`useAction`](#useactionaction) | you, with `run(payload)` from a handler | View to Logic, the answer back | unary or stream |
| [`useChannel`](#usechannelaction--params-ondata-) | the framework, after commit; both sides then send | both ways, for as long as it is open | channel (`method(params, channel)`) |

`useRead` reads a Logic action; it never touches the network itself. Give it only an action that is
safe to call again, since a re-render with new `params`, a `reload()` or a remount calls it again; one
that changes something goes through `useAction`. Name read actions as nouns (`actions.orders`,
`actions.profile`), and the ones that act as verbs (`actions.save`).

## Which one when

| Need | Use |
| --- | --- |
| State Logic reads or keeps | `data` in `definePage`; Logic changes it with `page.update(d => …)`, or `page.set({ key })` for whole keys |
| State only one piece of UI shows (a draft, an open menu) | [`useLocal`](#uselocalinitial) |
| A value kept across renders that the page never shows (a pointer's last position) | [`useRef`](#userefinitial); setting it renders nothing |
| Focus, scroll to or measure an element from a handler | [`useElement`](#useelement) |
| Select, replace text in or open the picker of an `<input>` or `<textarea>` | [`useEditor`](#useeditor) |
| State several pages show (session, cart) | a `defineStore` in Logic, changed with its `set`/`update`; a page shows it with `follow: { key: store.pick(…) }` |
| A wait or repeat only this UI shows (a "Copied" flash, a debounce, a carousel step) | [`useTimer`](#usetimer-and-useevery) / [`useEvery`](#usetimer-and-useevery) |
| A wait or poll whose result Logic keeps (refresh a feed, retry a request) | `page.after(ms, fn)` / `page.every(ms, fn)` in Logic, each returning `{ cancel() }` |
| Call Logic from a handler | the [action](#actions) itself (`onClick={actions.refresh}`); add [`useAction`](#useactionaction) to show its state |
| Progress or streamed output | an `async *` action, run with [`useAction`](#useactionaction), or started by render with [`useRead`](#usereadaction--params-enabled-) |
| Load when the component first renders, again when params change | [`useRead`](#usereadaction--params-enabled-) |
| A long-lived two-way line | a channel action, with [`useChannel`](#usechannelaction--params-ondata-) |
| The time on screen (a clock, "5 min ago") | [`useNow`](#usenowgranularity) |
| The window size, appearance, language or insets | `useEnv()` ([Layout](layout.md#insets-and-the-keyboard)) |
| A keyboard shortcut | [`useKeyCommand`](interaction.md#key-commands) |
| Back closes an in-page panel first; ask before leaving with unsaved work | [`useBackHandler`](#usebackhandleronback--enabled-) / [`useConfirmLeave`](#useconfirmleave-enabled-) |
| Play a video or show a web document | [`useVideo`, `useWebView`](video-and-web.md#players-and-documents) |
| Go to another page | `<button to={{ page, params }}>` ([composed controls](interaction.md#composed-controls)), or `<link to>` inside text ([links](text.md#links)); `lx.nav.go` in Logic when it decides |

## `view.data`

`view.data` is the Logic page's data (`definePage({ data })`, changed with `page.update`). It is deeply
read-only, and every update re-renders the page. `import type { View } from './$types'` types it, and
`view.actions`, from the page's Logic.

Use `page.set` to replace whole keys. Omit a key to keep its value, assign `null` if the data
type allows an empty value, or remove an optional key with `page.update(d => { delete d.item })`.
Assigning `undefined` directly to a draft field or a top-level patch key throws before the update commits.

## Actions

`view.actions` holds the Logic page's `actions`. Call one from an event handler (calling during render is refused with `VIEW_RENDER`) with at most one
JSON payload, then optionally `{ signal }` as `fetch` takes it; it returns a `Promise` of the action's JSON result. An `async *action()` generator is a streaming action and returns a
`Stream`. A failed action rejects with an error carrying `code` and `message`. An action promise that
rejects inside an event handler without a `catch` is reported in the page log.

An action that takes no payload can be the handler itself, `onClick={actions.refresh}` (it is called
without the press event); one that takes a payload is wrapped, `onClick={() => actions.open({ id })}`,
and passing it bare is a type error.

The first argument is the payload. Pass cancellation options second, including on `run`.
Use `actions.refresh()` for an ordinary call and `actions.refresh(undefined, { signal })` to cancel
one with no payload. With a payload, use `actions.search({ q }, { signal })`. A business object
such as `{ signal: undefined }` reaches Logic as `{}`, distinct from an omitted argument.
Aborting tells Logic to stop and rejects the call with the original reason. A signal already
aborted sends nothing.

A GPU View accepts up to 65,536 UTF-8 bytes of normalized JSON per action, read or channel payload.
Object fields holding `undefined` are omitted. Array holes and `undefined` elements count as `null`.
The traversal also visits at most 65,536 object fields, including omitted ones, at up to 64 levels
below the root. WebView limits the complete transport frame, including its headers.

Logic for the first example:

```ts
import { definePage } from '@lingxia/logic';

const names = new Map<string, string>([['u1', 'Ada']]);

export default definePage({
  data: { userId: 'u1' },
  actions: {
    async profile({ id }: { id: string }) { return { name: names.get(id) ?? '', plan: 'free' }; },
    async rename({ id, name }: { id: string; name: string }) { names.set(id, name); },
    async *summarize({ id }: { id: string }) {
      let tokens = 0;
      for (const token of `${names.get(id)} is on the free plan.`.split(' ')) { tokens++; yield { token: `${token} ` }; }
      return { tokens };
    },
  },
});
```

## How hooks keep their state

The build keys every hook call by its call site: the variable it is assigned to (`const draft =
useLocal('')` is `draft`) when that name is unique in the function, else its position there. A custom
hook's own calls are keyed under the site that calls it, so two calls of `useDraft()` keep two states.
Call order is never read at run time, so a hook may sit under a condition: while the call is skipped
its state is dropped, and it starts again from `initial` when it runs again. No hook takes a name.

In `lingxia dev`, saving a file swaps the page's code in place, and every component keeps its state:
`useLocal` values, `useRef` contents (a `Map`, a class instance, a function, as they are), running
timers. A component whose hooks changed (one added, removed, reordered or renamed, or a `useLocal`
given another initial value), or a custom hook it calls, starts again, with everything it renders.

A hook in a loop, or in a `.map`/`.forEach` callback, would share one state across its passes and
fails the build with `VIEW_HOOK`:

```tsx error VIEW_HOOK
import { useLocal } from '@lingxia/view';

export function render() {
  const rows = ['a', 'b'].map(id => {
    const open = useLocal(false);
    return <text key={id}>{open.value ? 'Open' : 'Closed'}</text>;
  });
  return <page>{rows}</page>;
}
```

Render each item as a keyed component that calls the hook:

```tsx
import { useLocal } from '@lingxia/view';

function Row({ label }: { label: string }) {
  const open = useLocal(false);
  return (
    <button onClick={() => open.set(value => !value)} className="flex-row justify-between px-4 py-3">
      <text>{label}</text>
      <text>{open.value ? 'Open' : 'Closed'}</text>
    </button>
  );
}

export function render() {
  return <page>{['Inbox', 'Archive'].map(label => <Row key={label} label={label} />)}</page>;
}
```

A function holding hooks that runs twice in one render (a helper called for two fields) fails with
`VIEW_HOOK`: call it once, or make it a component.

A hook returns the same object on every render of its call site; its fields are live and its methods
keep their identity. A closure that captures it, `onClick={() => save.run(form.value)}`, stays equal
while what else it captures holds, and a child given it as a prop does not re-run for it.

## `useLocal(initial)`

A cell of JSON state that belongs to the component instance ([Pages and components](pages-and-components.md)).

Match the cell to everything its control can write. A clearable amount needs
`useLocal<number | null>(1)`. A Select with `hasClear` needs a nullable choice, such as
`useLocal<Plan | null>(null)`. To display a value, pass `cell.value`. To observe a bound
control, pass `onChange` alongside `bind`. It runs once after the cell has changed.

- `.value` is deeply read-only. `.set(next)` replaces it and re-renders; it is refused during render
  (`VIEW_RENDER`); on a cell whose component has unmounted it does nothing, so a result that lands
  late needs no guard. `.set(latest => next)` derives the next value from the latest one, including
  one set earlier in the same turn.
- A cell holds state only. Focusing or editing the editor bound to it goes through the editor's
  `useEditor()` handle; see [after a server error](inputs-and-forms.md#after-a-server-error).
- Values are JSON: strings, numbers, booleans, `null`, arrays and plain objects. Object fields that
  are `undefined` are dropped. Functions, `Date`, `Map` and class instances are refused.
- A cell survives hot edits while its component's hooks stay the same.
- A `set` made while a render is being prepared applies when that render commits. A frame the screen
  only declined keeps the change for the next one; a frame that fails (the render throws, or its
  description is rejected with a `VIEW_*` error) discards it, and the page keeps its last good state.

## `useRef(initial)`

`{ current }`, kept across renders of its call site, for a value the page never shows: a pointer's
last position, an id handed out by a handler. Setting `current` renders nothing; anything on screen
belongs in `useLocal`. Unlike React's, it never holds an element: `ref` on an element takes a handle
from `useElement()`, `useEditor()` or `useCanvas()`, never a `useRef`. A dev hot swap keeps
`current` as it is.

## `useElement()`

A handle to one element, attached with `ref={handle}`; it is never null. From handlers:

- `focus()` focuses it on the next frame: a control, an editor, or a `tabIndex={-1}` element.
- `reveal({ block? })` scrolls it into view inside its `<scroll>`s once the render the handler causes
  is on screen (`block: 'start'` puts it at the top).
- `box` is its content box as last laid out, or `null` before, on every element with a box. Read in a
  handler it is the latest and renders nothing; read in render it subscribes, so the component
  re-renders a frame behind each change ([Layout](layout.md#reading-a-laid-out-size)).

```tsx
import { useElement, useLocal } from '@lingxia/view';

export function render() {
  const query = useLocal('');
  const field = useElement();
  const results = useElement();
  const width = useLocal(0);
  return (
    <page className="p-4 gap-3">
      <input ref={field} bind={query} aria-label="Search" className="px-3 py-2 rounded-lg border" />
      <button onClick={() => field.focus()} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Search</button>
      <button onClick={() => { results.reveal({ block: 'start' }); width.set(results.box?.width ?? 0); }} className="rounded-lg bg-surface-sunken px-4 py-2 text-text">Show results</button>
      <view ref={results} className="gap-2">
        <text>Results for {query.value}</text>
        <text className="text-xs tabular-nums">{width.value}</text>
      </view>
    </page>
  );
}
```

In render `focus()` and `reveal()` throw `VIEW_RENDER`. A call after the element left the page does nothing (dev
builds log it). A handle attaches to one element (`VIEW_REF` on a second) of its kind: a `useCanvas()`
handle (which also has `focus`, `reveal` and `box`) goes only on a 2D `<canvas>`, and a 2D `<canvas>` takes
only that (a `context="webgpu"` canvas takes `useElement()`); the wrong one is a type error, and refused at run time with `VIEW_REF` (`VIEW_CANVAS` on a
`<canvas>`).

### `useElement`, `onLayout` or `reveal(id)`

| Need | Use |
| --- | --- |
| Focus an element, or scroll one you render to it | a `useElement()` handle: `focus()`, `reveal()` |
| Show a size in the layout (a chart's width, whether text fits) | the handle's `box`, read in render |
| Act on each size change (tell Logic, start a measure-driven step) | `onLayout={({ width, height }) => …}` |
| Scroll to an element you have no handle for (a row by its data id, a heading by anchor) | `reveal(id)` with the element's `id` |
| Scroll a `<List>` to a row | its `useList()` handle's `scrollToIndex`; a row that is not rendered has no element |

A handle is one element you hold; `reveal(id)` finds one by `id` when the handler that scrolls is far
from the code that renders it.

## `useEditor()`

An `<input>` or `<textarea>`'s own handle, attached with `ref`: `focus()`, `reveal()` and `box` as a
`useElement()` handle has, and the editor's commands, whichever of `bind`, `value` with `onChange`, or
`defaultValue` holds its text:

- `setSelection(start, end)` selects (UTF-16 offsets); an unfocused editor keeps it for its next focus, and an editor the same handler opens takes it as it arrives.
- `replaceRange(start, end, text)` edits as typing would, the caret after the new text: a bound or
  `defaultValue` text changes at once, a controlled one through `onChange`. On a focused editor it is
  one undo step, a `setSelection` after it in the same handler included.
- `showPicker()` opens a date or time editor's picker.

Offsets that split a character or fall outside the text throw `VIEW_INPUT`. A `useEditor()` handle
goes only on an `<input>` or `<textarea>` (`VIEW_REF` elsewhere). See [styled text and
paste](inputs-and-forms.md#styled-text-and-paste).

## `useTimer()` and `useEvery`

Timers for what only this UI shows; polling and anything Logic keeps stay in Logic.

- `useTimer()` is a one-shot. From a handler, `after(ms, fn?)` calls `fn` once `ms` later, replacing
  any wait pending; `cancel()` drops it. `running` is true while it waits and re-renders what reads it.
- `useEvery(ms, callback, { enabled? })` calls the latest render's `callback` every `ms` (at least 100) while the
  component is on the page and `enabled` is not false. A new `ms`, or `enabled` turning true, starts a
  full interval again; other renders leave the wait alone.
- They count the page's shown time: hidden, in the background or under a test's `still`, they wait.
  A component that leaves takes its timers; a call on its handle then does nothing (dev builds warn once).
- A callback runs as a handler: its `set`s render, and a throw keeps the writes before it and fails
  as a handler would. `after` from a callback waits at least 100 ms.
- Bounds (`VIEW_TIMER`): up to 600000 ms, 64 pending per page. A longer wait is a deadline: keep it
  and read `useNow`. Repetition under 100 ms is motion: a transition, `animate-*` or a canvas `paintFrame`.

```tsx
import { useEvery, useLocal, useTimer } from '@lingxia/view';

export function render() {
  const copied = useTimer();
  const draft = useLocal('');
  const query = useLocal('');
  const settle = useTimer();
  const slide = useLocal(0);
  useEvery(5000, () => slide.set(n => (n + 1) % 3));
  return (
    <page className="p-4 gap-3">
      <button onClick={() => copied.after(1500)} className="rounded-lg bg-surface-sunken px-4 py-2 text-text">
        {copied.running ? 'Copied' : 'Copy link'}
      </button>
      <input bind={draft} aria-label="Search" onChange={() => settle.after(300, () => query.set(draft.value))} className="px-3 py-2 rounded-lg border" />
      <text>Results for {query.value} · slide {slide.value + 1}</text>
    </page>
  );
}
```

In tests, `screen.advance(ms)` runs each timer at its own time and renders between.

## `useNow(granularity)`

The wall clock in epoch ms, floored to the `'second'` or `'minute'`. The component re-renders when it
steps, and only while the page shows. Read time in render this way, never with `Date.now()`, which
would not re-render and differs from a test's clock. Pick the coarsest step the text needs: a
"5 min ago" label takes `'minute'`.

```tsx
import { format, useNow } from '@lingxia/view';

export function render() {
  const now = useNow('second');
  return (
    <page className="p-4">
      <text className="text-3xl tabular-nums">{format.date(now, 'time')}</text>
    </page>
  );
}
```

A deadline past a timer's ten-minute bound is a `useNow` comparison: keep the deadline in state or
`data` and render `now >= deadline`. In tests, `render(page, { now })` pins the clock and
`screen.advance(ms)` moves it.

## `AbortController` and `AbortSignal`

The standard pair is a global in every page: `new AbortController()`, `controller.abort(reason?)`,
`signal.aborted`, `signal.reason`, `throwIfAborted()`, `addEventListener('abort', fn, { once, signal })`,
`AbortSignal.abort(reason?)` and `AbortSignal.any(signals)`. `AbortSignal.timeout(ms)` differs from the
web: it counts the page's shown time as a timer does, so it waits while the page is hidden, it takes at
most ten minutes, and it holds one of the page's timer slots until it fires. An abort listener that
throws fails like a handler.

`useAbortSignal()` is a signal that aborts when the component unmounts: the same one on every render,
a fresh one when the component mounts again. Its reason is an `LxError` with code `E_ABORT` (named
`AbortError`), so `isLxError(e, 'E_ABORT')` covers it as it covers every cancel. Hand it to the work a
handler starts, or combine it with your own controller's: `AbortSignal.any([unmount, mine.signal])`.

## Resources

`useRead`, `useAction` and `useChannel` return a resource whose `status` says where it is. Narrowing
on it narrows the rest: under `status === 'done'` the `value` is not `null` (on a stream, `result`); under `'failed'`,
`error` is an `LxError` (`{ name, code, message }`, with `reason` and `data` when Logic gave them): the
`code` and `data` a Logic handler's `throw new LxError(message, { code, data })` gave; any other throw,
and a failure in the View itself, is `E_INTERNAL`.
`pending` is the shortcut for "in flight".

An awaited action call rejects with the same `LxError`; narrow it with `isLxError(e, 'E_NOT_FOUND')`,
never `instanceof`.

A page's own codes (upper snake case, never starting `E_`, `BRIDGE_` or `VIEW_`) are declared with
their `data` in its Logic, `definePage({ errors: type<{ OUT_OF_STOCK: { sku: string } }>(), … })`, and
thrown as `new LxError(message, { code: 'OUT_OF_STOCK', data: { sku } })`; in a dev build a code
outside that grammar throws `E_INVALID_ARG` at the `new`. Through `View<typeof page>`, a
resource's `error` then holds those codes and the framework's: `isLxError(buy.error, 'OUT_OF_STOCK')`
types `buy.error.data` as `{ sku: string }`, and a code the page cannot fail with does not compile. A
caught rejection stays untyped.

## `useAction(action)`

One action called from handlers, with its state. `run(payload?)` calls it and never rejects, so it can
be the handler itself: `<button onClick={save.run} disabled={save.pending}>`. It resolves
`{ ok: true, value }` (`value` is `null` for an action that returns nothing) or `{ ok: false, error }`:
`if ((await save.run(draft)).ok) draft.set('')`. `status` is `idle`, `pending`, `done` (with `value`)
or `failed` (with `error`), or `canceled` after `cancel()`, which tells Logic and resolves the run
`{ ok: false }` with `E_ABORT`. `run(payload, { signal })` takes a signal as the action does; an abort
is a cancel. Unmounting cancels the call in flight. Several actions that share one busy state compose:
`const busy = [add, remove].some(write => write.pending);`. An action is also a handler by itself
(`onClick={actions.pick}`); then a failure goes to the page log.

On a streaming (`async *`) action, `run(...)` starts the stream, canceling one already running, and
resolves with its return value (`E_ABORT` when canceled); `cancel()` stops it. `status` adds
`streaming` and `canceled`; `value` is the latest item and `result` the return value once `done`.
Unmounting cancels the stream, and late items from a replaced stream are ignored.

```tsx
import { errorText, useAction } from '@lingxia/view';
import type { View } from './$types';

export function render({ actions }: View) {
  const upload = useAction(actions.upload);
  return (
    <page className="p-4 gap-3">
      <button onClick={() => upload.run({ name: 'photo.jpg' })} disabled={upload.pending} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Upload</button>
      {upload.status === 'streaming' && <text className="tabular-nums">{upload.value.percent}%</text>}
      {upload.status === 'done' && <text>Sent {upload.result.bytes} bytes</text>}
      {upload.status === 'failed' && <text role="alert" className="text-danger">{errorText(upload.error)}</text>}
      {upload.pending && <button onClick={upload.cancel} className="rounded-lg bg-surface-sunken px-4 py-2 text-text">Cancel</button>}
    </page>
  );
}
```

```ts
import { definePage } from '@lingxia/logic';

export default definePage({
  actions: {
    async *upload({ name }: { name: string }) {
      for (const percent of [25, 50, 75, 100]) yield { percent };
      return { name, bytes: 2048 };
    },
  },
});
```

For frequent items (tokens, progress ticks), `useAction(action, { onData })` hands each item to
`onData` instead: the resource then has no `value`, so the page renders only when `onData` sets a cell
(the first example appends each token to `summary`).

## `useRead(action, { params?, enabled? })`

Pass the page action directly. A wrapper such as `() => actions.find(id)` loses the action's
identity. For a component prop, use `View['actions']['find']` or `CallAction<[id: string], User>`.
A disabled read can omit required params, e.g. `useRead(actions.find, id ? { params: id } : { enabled: false })`.

The framework calls the action after the frame that declares it commits, and again whenever `params`
(compared as JSON) changes; `enabled: false` holds it off. Give it an action that is safe to call again;
one that changes something goes through `useAction`.

| Field | Meaning |
| --- | --- |
| `status` | `idle`, `pending`, `done` or `failed` |
| `pending` | a call is in flight |
| `value` | the last successful result, or `null`; kept while a new call runs |
| `stale` | `value` belongs to an earlier call than the one in flight or failed |
| `error` | the last failure under `failed`, else `null` |
| `reload()` | call again with the same params; resolves when it settles |

A call superseded by new params, or in flight when the component unmounts, is canceled: Logic is told,
and a result that still arrives is dropped.

On a streaming action, `useRead` starts the stream from render: `value` is the latest item,
`status` adds `streaming`, and `result` is the return value once `done` ([Streams](#streams)).

## Streams

An `async *` action yields items and then returns a result. `useRead` and `useAction` show both:

| `status` | `pending` | `value` | `result` |
| --- | --- | --- | --- |
| `pending`: called, no item yet | `true` | the previous call's last item, or `null` | `null` |
| `streaming`: items arriving | `true` | the latest item of this call | `null` |
| `done` | `false` | the last item, or `null` if none came | the return value |
| `failed`, `canceled` | `false` | the last item that came, or `null` | `null` |

`value` is what the stream said last; `result` is its answer. Render progress from `value` and the
outcome from `result`. On `useRead`, `stale` is true while `value` still belongs to an earlier call: from
a reload or new `params` until the new stream's first item, or to the end of one that yields none.
`useAction` drops the previous value at each `run`, so it has no `stale`.

`run(...)` on a stream resolves an `ActionOutcome` for the whole call: `{ ok: true, value }` where
`value` is the return value, not an item, or `{ ok: false, error }` for a failure, a `cancel()` or a
newer `run` that replaced it (`E_ABORT`). With `onData`, each item goes to the callback and the resource
has no `value`; `result` and the outcome stay the same.

## `useChannel(action, { params?, onData? })`

A two-way channel to a Logic method `method(params, channel)`. It opens after commit and reopens when
`params` changes. `status` is `closed`, `connecting`, `connected` or `failed`; `value` is the latest
message, or `onData` receives each one (and there is then no `value`). `send(payload)` sends to Logic,
and throws `BRIDGE_STREAM_CLOSED` while it is not connected. When Logic ends it with an error, `status`
is `failed` and `error` holds it. `close()` closes it and keeps it closed across re-renders;
`connect()` opens it again. Unmounting closes it.

```tsx
import { useChannel } from '@lingxia/view';
import type { View } from './$types';

export function render({ actions }: View) {
  const ticker = useChannel(actions.ticker, { params: { symbol: 'AAPL' } });
  return (
    <page className="p-4 gap-2">
      <text className="text-3xl font-bold tabular-nums">{ticker.value ? ticker.value.price.toFixed(2) : '---'}</text>
      <text className="text-xs">{ticker.status === 'connected' ? 'Live' : ticker.status === 'connecting' ? 'Connecting…' : 'Offline'}</text>
      <button onClick={() => ticker.send({ symbol: 'MSFT' })} disabled={ticker.status !== 'connected'} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Watch MSFT</button>
    </page>
  );
}
```

Its Logic types the channel with `PageChannel<Send, Receive>`:

```ts
import { definePage, type PageChannel } from '@lingxia/logic';

type Tick = { symbol: string; price: number };

export default definePage({
  actions: {
    ticker(params: { symbol: string }, channel: PageChannel<Tick, { symbol: string }>) {
      let symbol = params.symbol;
      channel.onData(next => { symbol = next.symbol; });
      channel.send({ symbol, price: 100 });
    },
  },
});
```

`channel.onData` hands Logic each message the View sends. `closed` settles once, when either side ends
the channel, with `{ error? }`; it never rejects. `channel.close({ code, message })` ends it in failure.

## `useConfirmLeave({ enabled? })`

While `enabled` (the default), a back gesture or a tap on home does not leave the page. Instead
`leaving` becomes `'back'` or `'home'`; show a confirmation and call `leave()` to go on or `stay()` to
keep the page. `request(reason)` asks the same question from your own button. `error` is set when the
host could not install the guard. Nested guards answer newest first, and every guard must accept.

```tsx
import { useConfirmLeave, useLocal } from '@lingxia/view';

export function render() {
  const saved = useLocal('');
  const draft = useLocal('');
  const guard = useConfirmLeave({ enabled: draft.value !== saved.value });
  return (
    <page className="p-4 gap-3">
      <textarea bind={draft} aria-label="Draft" className="border border-line-strong" />
      <button onClick={() => saved.set(draft.value)} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Save</button>
      <dialog open={guard.leaving !== null} onOpenChange={() => guard.stay()} aria-label="Discard changes?" className="gap-2 p-4 rounded-xl bg-surface-overlay">
        <text>Discard your changes?</text>
        <view className="flex-row gap-2">
          <button onClick={() => guard.stay()} className="rounded-lg bg-surface-sunken px-4 py-2 text-text">Keep editing</button>
          <button onClick={() => guard.leave()} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Discard</button>
        </view>
      </dialog>
    </page>
  );
}
```

A page that leaves the stack is parked: its local state is released and it renders afresh if it is
shown again. Until then automation still reads its last frame, and refuses to act on it
([data-testid](pages-and-components.md#data-testid)).

## `useBackHandler(onBack, { enabled? })`

While `enabled` (the default), Back calls `onBack` instead of leaving the page: close an in-page panel
first. The newest handler wins, and Home is never caught. An open dialog or popover takes Back before
any handler; keep it open with its own `onCloseRequest` ([Overlays](overlays.md)), not a back handler.

| Back should | Use |
| --- | --- |
| close an open dialog, popover or sheet | nothing: it closes; `onCloseRequest` can keep it open |
| close an in-page panel that is not an overlay | `useBackHandler` |
| ask before leaving the page with unsaved work | `useConfirmLeave`, which also catches Home |

```tsx
import { useBackHandler, useLocal } from '@lingxia/view';

export function render() {
  const filters = useLocal(false);
  useBackHandler(() => filters.set(false), { enabled: filters.value });
  return (
    <page className="p-4 gap-3">
      <button onClick={() => filters.set(true)} className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid">Filters</button>
      {filters.value && <view className="gap-2 rounded-xl bg-surface-sunken p-4"><text>Only in stock</text></view>}
    </page>
  );
}
```

## When a component unmounts

Unmounting ends what its hooks started: a `useRead` or `useAction` call in flight is canceled and Logic
is told, a `useChannel` closes, timers are dropped, `useAbortSignal()` aborts, and `useConfirmLeave`,
`useBackHandler` and `useKeyCommand` stop listening. Its `useLocal` and `useRef` state is gone; a remount
starts from `initial`.

A hook's methods called after that, say by a handler that resumes after an `await`, do nothing and
never throw: a dev build warns once, and a method that returns a Promise settles it with `E_ABORT`
(`run` resolves `{ ok: false }`). A handler that rejects with `E_ABORT` was canceled, not failed, so
it is not reported, and such a handler needs no mounted check. The one exception is `send` on a closed
channel, which throws `BRIDGE_STREAM_CLOSED`.

## Errors and stale data

Every resource reports failures in `error` under `status: 'failed'`, never by throwing into render.
Show `errorText(error)`, words in the page's language chosen by `reason` when it has words of its own, else by `code` (`message` is English for a log), and offer
`reload()`/`run()`/`connect()`. While a reload runs, `value` keeps the old result and `stale` is
`true`, so dim it rather than blanking the screen.

## What the View cannot do

The View runs in an isolate without host capabilities: no `lx`, `fetch`, `XMLHttpRequest`, `WebSocket`,
`setTimeout`, `setInterval`, `requestAnimationFrame` or storage. Its waits are
[`useTimer` and `useEvery`](#usetimer-and-useevery). Polling, network and persistence live in Logic;
send their results through `data`, an action, a stream or a channel. A render that runs past its budget is kept and warned about (`VIEW_OVERRUN`); only a runaway script stops the page (`VIEW_TIMEOUT`), which reloads when shown again.
