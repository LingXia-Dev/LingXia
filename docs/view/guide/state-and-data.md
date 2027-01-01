# State and data

A page needs data from somewhere, and it needs to remember small things while someone uses it. This
chapter covers both: getting data from Logic, and keeping local state in the View.

```tsx data={"userId":"u1"}
import { errorText, useLocal, useRead, useAction } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const profile = useRead(actions.profile, { params: { id: data.userId } });
  const draft = useLocal('');
  const summary = useLocal('');
  const summarize = useAction(actions.summarize, {
    onData: chunk => summary.set(text => text + chunk.token),
  });
  const save = async () => {
    await actions.rename({ id: data.userId, name: draft.value });
    await profile.reload();
  };
  return (
    <page className="p-4 gap-3">
      {profile.status === 'failed' && (
        <text role="alert" className="text-sm text-danger">
          {errorText(profile.error)}
        </text>
      )}
      <text className={profile.stale ? 'text-lg opacity-50' : 'text-lg'}>
        {profile.value?.name ?? (profile.pending ? 'Loading…' : '')}
      </text>
      <input
        bind={draft}
        aria-label="New name"
        className="px-3 py-2 rounded-lg border"
      />
      <button
        disabled={!draft.value}
        onClick={save}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Rename
      </button>
      <button
        onClick={() => {
          summary.set('');
          summarize.run({ id: data.userId });
        }}
        disabled={summarize.pending}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Summarize
      </button>
      <text className="text-sm whitespace-pre-wrap">{summary.value}</text>
    </page>
  );
}
```

Its Logic:

```ts
import { definePage } from '@lingxia/logic';

const names = new Map<string, string>([['u1', 'Ada']]);

export default definePage({
  data: { userId: 'u1' },
  actions: {
    async profile({ id }: { id: string }) {
      return { name: names.get(id) ?? '', plan: 'free' };
    },
    async rename({ id, name }: { id: string; name: string }) {
      names.set(id, name);
    },
    async *summarize({ id }: { id: string }) {
      let tokens = 0;
      for (const token of `${names.get(id)} is on the free plan.`.split(' ')) {
        tokens++;
        yield { token: `${token} ` };
      }
      return { tokens };
    },
  },
});
```

## Where to keep something

| It is | Keep it in |
| --- | --- |
| Data the page shows, which Logic reads or saves | `data` in `definePage` |
| Shown by one piece of UI only: a draft, an open menu | [`useLocal`](#remember-something-uselocal) |
| Remembered but never shown: a pointer's last position | [`useRef`](#remember-without-showing-useref) |
| Shared by several pages: a session, a cart | a `defineStore` in Logic; changed with its `set` or `update`; a page shows it with `follow: { key: store.pick(…) }` |

## Data from Logic: `data`

`data` is what the page's Logic holds. Logic changes it with `page.update(d => …)`, and the page renders
again. The View can read it but not change it. `import type { View } from './$types'` gives it its types.

To replace whole keys, Logic can also use `page.set({ key })`.

## Actions

To ask Logic for something, call an action from a handler:

```jsx
<button onClick={() => actions.open({ id })}>
<button onClick={actions.refresh}>
```

An action takes one JSON value at most and returns a promise. One that takes nothing can be the handler
itself, as in the second line. With a payload you need the arrow function; passing the action bare is
a type error.

You cannot call an action while rendering (`VIEW_RENDER`). To load something when a component appears,
use `useRead`.

## Three data hooks

A bare action call does not show that it is busy or that it failed. These hooks do:

| Hook | Use it to | Starts |
| --- | --- | --- |
| [`useRead`](#load-something-useread) | load something to show | by itself, and again when `params` change |
| [`useAction`](#run-something-useaction) | do something when a person asks | when you call `run(payload)` |
| [`useChannel`](#talk-both-ways-usechannel) | keep a line open in both directions | by itself; then both sides send |

Name actions you read as nouns (`actions.orders`) and actions that do something as verbs
(`actions.save`). `useRead` may call an action again at any time, so give it only one that is safe to
repeat.

## Load something: `useRead`

`useRead(action, { params?, enabled? })` loads when the component first appears, and again whenever `params`
change. The first example reads a
profile this way.

| Field | Meaning |
| --- | --- |
| `status` | `idle`, `pending`, `done` or `failed` |
| `pending` | a call is on its way |
| `value` | the last good result, or `null`; it stays while a new call runs |
| `stale` | `value` is from an earlier call than the one now running or failed |
| `error` | why it failed, or `null` |
| `reload()` | call again with the same params; resolves when it settles |

- `enabled: false` holds the call back until you are ready. Required params may then be left out:
  `useRead(actions.find, id ? { params: id } : { enabled: false })`.
- Pass the action itself. A wrapper such as `() => actions.find(id)` hides which action it is.
- When the params change or the component leaves, a call still running is canceled and its result
  dropped.

## Errors and stale data

A failed call never breaks the render. It sets `status` to `'failed'` and fills `error`.

- Show `errorText(error)`. It is in the page's language. `error.message` is English, for the log.
- Offer a way to try again: `reload()`, `run()` or `connect()`.
- While a reload runs, the old `value` is still there and `stale` is true. Dim it rather than blank the
  screen.

## Run something: `useAction`

`useAction(action)` runs one action and shows how it is going. `run` never rejects, so it can be the handler:

```jsx
const save = useAction(actions.save);
<button onClick={save.run} disabled={save.pending}>
```

`run` resolves to `{ ok: true, value }` or `{ ok: false, error }`, which lets you react to success:

```ts
if ((await save.run(draft.value)).ok) draft.set('');
```

`status` is `idle`, `pending`, `done` (with `value`), `failed` (with `error`) or `canceled`. `cancel()`
stops the call and tells Logic. If several actions should look busy together, combine them:
`const busy = [add, remove].some(write => write.pending);`.

## Show progress: streams

For progress, or an answer that arrives word by word, write the action as `async *`. It *yields* items,
then *returns* a result:

```tsx
import { errorText, useAction } from '@lingxia/view';
import type { View } from './$types';

export function render({ actions }: View) {
  const upload = useAction(actions.upload);
  return (
    <page className="p-4 gap-3">
      <button
        onClick={() => upload.run({ name: 'photo.jpg' })}
        disabled={upload.pending}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Upload
      </button>
      {upload.status === 'streaming' && (
        <text className="tabular-nums">{upload.value.percent}%</text>
      )}
      {upload.status === 'done' && <text>Sent {upload.result.bytes} bytes</text>}
      {upload.status === 'failed' && (
        <text role="alert" className="text-danger">
          {errorText(upload.error)}
        </text>
      )}
      {upload.pending && (
        <button
          onClick={upload.cancel}
          className="rounded-lg bg-surface-sunken px-4 py-2 text-text"
        >
          Cancel
        </button>
      )}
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

`value` is the latest item and `result` is what the action returned. `useRead` can show a stream too;
it starts it by itself.

When items come very fast, as words from a language model do, pass `onData`:
`useAction(action, { onData })`. Each item goes to your function, there is no `value`, and the page
renders only when you set something. The first example adds each word to `summary` like this.

## Talk both ways: `useChannel`

A stream only runs one way. Use a channel, `useChannel(action, { params?, onData? })`, when the page also has something to say while it is open:

```tsx
import { useChannel } from '@lingxia/view';
import type { View } from './$types';

export function render({ actions }: View) {
  const ticker = useChannel(actions.ticker, { params: { symbol: 'AAPL' } });
  return (
    <page className="p-4 gap-2">
      <text className="text-3xl font-bold tabular-nums">
        {ticker.value ? ticker.value.price.toFixed(2) : '---'}
      </text>
      <text className="text-xs">
        {ticker.status === 'connected'
          ? 'Live'
          : ticker.status === 'connecting'
            ? 'Connecting…'
            : 'Offline'}
      </text>
      <button
        onClick={() => ticker.send({ symbol: 'MSFT' })}
        disabled={ticker.status !== 'connected'}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Watch MSFT
      </button>
    </page>
  );
}
```

Logic types the channel with `PageChannel<Send, Receive>`:

```ts
import { definePage, type PageChannel } from '@lingxia/logic';

type Tick = { symbol: string; price: number };

export default definePage({
  actions: {
    ticker(
      params: { symbol: string },
      channel: PageChannel<Tick, { symbol: string }>,
    ) {
      let symbol = params.symbol;
      channel.onData(next => {
        symbol = next.symbol;
      });
      channel.send({ symbol, price: 100 });
    },
  },
});
```

It opens once the component is on screen and opens again when `params` change. `value` is the latest
message, or `onData` receives each one. `close()` closes it for good, `connect()` opens it again, and it
closes by itself when the component leaves.

## Remember something: `useLocal`

`useLocal(initial)` keeps a value that belongs to one component. Read `.value`; change it with `.set`:

```ts
const open = useLocal(false);
open.set(true);
open.set(value => !value);   // from the latest value
```

- It holds JSON: strings, numbers, booleans, `null`, arrays and plain objects. A `Date`, a `Map` or a
  function is refused.
- To connect it to a control, pass `bind={draft}`. Add `onChange` to be told after it has changed.
- Its type must allow everything the control can write. A number field that can be cleared needs
  `useLocal<number | null>(1)`, and a Select with `hasClear` needs, say, `useLocal<Plan | null>(null)`.
- You cannot `set` while rendering (`VIEW_RENDER`).

## Remember without showing: `useRef`

`{ current }`, for a value nobody sees, such as a pointer's last position. Setting it renders nothing.

Unlike in React, it does not hold an element. For that, use `useElement()`.

## Reach an element: `useElement`

A handle to one element, so that a handler can focus it, scroll to it or measure it:

```tsx
import { useElement, useLocal } from '@lingxia/view';

export function render() {
  const query = useLocal('');
  const field = useElement();
  const results = useElement();
  const width = useLocal(0);
  return (
    <page className="p-4 gap-3">
      <input
        ref={field}
        bind={query}
        aria-label="Search"
        className="px-3 py-2 rounded-lg border"
      />
      <button
        onClick={() => field.focus()}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Search
      </button>
      <button
        onClick={() => {
          results.reveal({ block: 'start' });
          width.set(results.box?.width ?? 0);
        }}
        className="rounded-lg bg-surface-sunken px-4 py-2 text-text"
      >
        Show results
      </button>
      <view ref={results} className="gap-2">
        <text>Results for {query.value}</text>
        <text className="text-xs tabular-nums">{width.value}</text>
      </view>
    </page>
  );
}
```

- `focus()` moves focus to it: a control, an editor or an element with `tabIndex={-1}`.
- `reveal({ block? })` scrolls it into view. `block: 'start'` puts it at the top.
- `box` is its size inside padding and border, or `null` before the first layout
  ([Layout](layout.md#reading-a-laid-out-size)).

The handle itself is never null.

### Which one to use

| You want to | Use |
| --- | --- |
| Focus an element or scroll to it | `useElement()`: `focus()`, `reveal()` |
| Show or use a size while rendering | the handle's `box` |
| Act on each change of size | `onLayout={({ width, height }) => …}` |
| Scroll to something rendered elsewhere, known by its `id` | `reveal(id)` |
| Scroll a `<List>` to a row | `scrollToIndex` of its `useList()`; a row that is not rendered has no element |

## Edit a field's text: `useEditor`

The handle for an `<input>` or `<textarea>`. It has everything `useElement()` has, and:

- `setSelection(start, end)` selects text.
- `replaceRange(start, end, text)` edits as typing would, with the caret after the new text.
- `showPicker()` opens the picker of a date or time field.

See [styled text and paste](inputs-and-forms.md#styled-text-and-paste).

## Wait or repeat: `useTimer` and `useEvery`

For a "Copied" label that goes away, a search that waits until typing stops, or a picture that changes
every few seconds:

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
      <button
        onClick={() => copied.after(1500)}
        className="rounded-lg bg-surface-sunken px-4 py-2 text-text"
      >
        {copied.running ? 'Copied' : 'Copy link'}
      </button>
      <input
        bind={draft}
        aria-label="Search"
        onChange={() => settle.after(300, () => query.set(draft.value))}
        className="px-3 py-2 rounded-lg border"
      />
      <text>
        Results for {query.value} · slide {slide.value + 1}
      </text>
    </page>
  );
}
```

- `useTimer()` waits once. `after(ms, fn?)` starts it and replaces a wait already running. `cancel()`
  drops it. `running` is true while it waits.
- `useEvery(ms, callback, { enabled? })` repeats, at least 100 ms apart, while the component is on the
  page.

Both stop counting while the page is hidden. If Logic should keep the result, such as refreshing a feed
or retrying a request, wait there: `page.after(ms, fn)` and `page.every(ms, fn)`, each returning
`{ cancel() }`.

## Show the time: `useNow`

`useNow('second')` is the current time, for a clock or a "5 min ago" label. The component renders again each `'second'` or
`'minute'`; choose the coarser one if it is enough.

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

Do not use `Date.now()` while rendering: the page would not update, and a test could not set the time.

## Let Back close a panel: `useBackHandler`

`useBackHandler(onBack, { enabled? })` lets Back close something in the page before it leaves the page. It is on
unless you pass `enabled: false`:

```tsx
import { useBackHandler, useLocal } from '@lingxia/view';

export function render() {
  const filters = useLocal(false);
  useBackHandler(() => filters.set(false), { enabled: filters.value });
  return (
    <page className="p-4 gap-3">
      <button
        onClick={() => filters.set(true)}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Filters
      </button>
      {filters.value && (
        <view className="gap-2 rounded-xl bg-surface-sunken p-4">
          <text>Only in stock</text>
        </view>
      )}
    </page>
  );
}
```

| Back should | Use |
| --- | --- |
| close an open dialog, popover or sheet | nothing; it does. `onCloseRequest` can keep it open ([Overlays](overlays.md)) |
| close a panel in the page | `useBackHandler` |
| ask before leaving with unsaved work | `useConfirmLeave`, which also catches Home |

## Ask before leaving: `useConfirmLeave`

Asks before someone leaves with unsaved work. It is on unless you pass
`enabled: false`. Back or Home then does not leave; `leaving`
becomes `'back'` or `'home'`, and you show the question. `leave()` goes on, `stay()` remains.

```tsx
import { useConfirmLeave, useLocal } from '@lingxia/view';

export function render() {
  const saved = useLocal('');
  const draft = useLocal('');
  const guard = useConfirmLeave({ enabled: draft.value !== saved.value });
  return (
    <page className="p-4 gap-3">
      <textarea
        bind={draft}
        aria-label="Draft"
        className="border border-line-strong"
      />
      <button
        onClick={() => saved.set(draft.value)}
        className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
      >
        Save
      </button>
      <dialog
        open={guard.leaving !== null}
        onOpenChange={() => guard.stay()}
        aria-label="Discard changes?"
        className="gap-2 p-4 rounded-xl bg-surface-overlay"
      >
        <text>Discard your changes?</text>
        <view className="flex-row gap-2">
          <button
            onClick={() => guard.stay()}
            className="rounded-lg bg-surface-sunken px-4 py-2 text-text"
          >
            Keep editing
          </button>
          <button
            onClick={() => guard.leave()}
            className="rounded-lg bg-accent-solid px-4 py-2 text-on-accent-solid"
          >
            Discard
          </button>
        </view>
      </dialog>
    </page>
  );
}
```

`request(reason)` asks the same question from a button of your own.

## Tilt and heading: `useMotion` and `useCompass`

For a level, a compass or a game that is steered by tilting the phone. It needs no declaration
and no permission prompt.

```tsx
import { useCompass } from '@lingxia/view';

const problems: Record<string, string> = {
  E_NOT_SUPPORTED: 'This device has no compass.',
  E_PERMISSION_DENIED: 'This page may not use the compass.',
};

export function render() {
  const compass = useCompass({ smoothingMs: 150 });
  const heading =
    compass.value && compass.value.accuracy !== 'unreliable'
      ? `${Math.round(compass.value.headingDeg) % 360}°`
      : '--';
  return (
    <page className="p-4">
      <text className="text-3xl tabular-nums">{heading}</text>
      {compass.error && (
        <text>{problems[compass.error.code] ?? 'The compass stopped working.'}</text>
      )}
    </page>
  );
}
```

| `status` | It means |
| --- | --- |
| `active` | `value` is the latest sample |
| `pending` | no sample yet, or none for a while |
| `paused` | the page is hidden; one under a sheet goes on |
| `idle` | `enabled` is `false` |
| `failed` | `error.code` tells why; `enabled` off and on again retries |

`value` is `null` in all of them but `active`.

| `error.code` | It means |
| --- | --- |
| `E_NOT_SUPPORTED` | the device has no such sensor; on a desktop that is usual |
| `E_PERMISSION_DENIED` | the host app keeps this page from it, or it is a plugin's page |
| `E_IO` | the sensor stopped working |

| Option | Meaning |
| --- | --- |
| `enabled` | `false` turns the sensor off; `true` if left out |
| `intervalMs` | the shortest time between two samples, 10 to 1000; the device may be slower. 100 if left out, and 16 with `mode: 'frame'` |
| `smoothingMs` | evens out jitter: the time in which the value makes about two thirds of a change, 0 (off, the default) to 2000 |
| `axes` | `'screen'`, the default: x is to the right and y to the top of the page as it is now; `'device'`: of the phone as it is normally held |

- `headingDeg` is where the top edge points, clockwise from magnetic north. Near metal, or with the
  phone held upright, `accuracy` is `'unreliable'`: do not show a direction then.
- `tilt.pitchDeg` is positive with the top edge raised, `tilt.rollDeg` with the right edge lowered. A
  ball on a canvas rolls toward `x: rollDeg, y: pitchDeg`, as a canvas counts y downwards.
- To set a zero, keep a `tilt` and subtract it. Pitch and roll change places when the screen turns: set
  it again then, or use `axes: 'device'`.
- `attitude` is the full rotation, or `null` on a device that cannot tell. Its direction around the
  vertical is arbitrary, so set that zero anew when `attitude.referenceId` changes.

To draw each frame, `useMotion({ mode: 'frame' })` gives `current` in place of `value`. Read it in
[`paintFrame`](canvas.md#motion-paintframe) or a handler; the component does not render for new samples.
Two frames may see the same one: compare `timeStamp`.

The Runner has no sensors, so it stands for a phone that lies flat and faces north. Tilt and turn it
with `lxdev sensors pose --pitch 30 --heading 90`, or `t.sensors.pose` in a test.

Logic reads shakes, acceleration and turning rates: `page.sensors.open('shake').onSample(…)`, or
`await page.sensors.read('gyroscope')`. See `lingxia api page.sensors`. There is no step counter.

## Other needs

| Need | Use |
| --- | --- |
| Window size, dark mode, language, insets | `useEnv()` ([Layout](layout.md#insets-and-the-keyboard)) |
| A keyboard shortcut | [`useKeyCommand`](interaction.md#key-commands) |
| Play a video or show a web document | [`useVideo`, `useWebView`](video-and-web.md#players-and-documents) |
| Go to another page | `<button to={{ page, params }}>` ([composed controls](interaction.md#composed-controls)), or `<link to>` inside text ([links](text.md#links)); `lx.nav.go` when Logic decides |

## Details

### How hooks keep their state

The build tells hook calls apart by where they stand in your code: by the variable they are assigned to,
if its name is unique in the function, otherwise by position. This has a few effects:

- A hook may sit under a condition. While it is skipped, its state is dropped, and it starts again from
  its first value.
- A custom hook used twice keeps two states. No hook takes a name.
- A hook inside a loop or a `.map` callback would share one state, so it fails:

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

Make each item a component with a `key` instead:

```tsx
import { useLocal } from '@lingxia/view';

function Row({ label }: { label: string }) {
  const open = useLocal(false);
  return (
    <button
      onClick={() => open.set(value => !value)}
      className="flex-row justify-between px-4 py-3"
    >
      <text>{label}</text>
      <text>{open.value ? 'Open' : 'Closed'}</text>
    </button>
  );
}

export function render() {
  return (
    <page>
      {['Inbox', 'Archive'].map(label => (
        <Row key={label} label={label} />
      ))}
    </page>
  );
}
```

A helper function that holds hooks and runs twice in one render fails the same way.

Saving a file in `lingxia dev` keeps every component's state, `useRef` contents and running timers. A
component starts again, with everything in it, if one of its hooks (or of a custom hook it calls) was
added, removed, moved or renamed, or if a `useLocal` got another first value.

A hook returns the same object on every render, and its methods stay the same. Passing it to a child
does not make the child render again.

### Data and payloads

- Omit a key in `page.set` to keep its value. Assign `null` if the type allows it. Remove an optional key
  with `page.update(d => { delete d.item })`. Assigning `undefined` directly to a draft field or a
  top-level patch key throws before anything changes.
- One action, read or channel payload holds at most 65,536 bytes of JSON in UTF-8, 65,536 object fields
  (omitted ones count) and 64 levels below the root. In a WebView page the limit is on the whole message,
  headers included.
- Object fields that are `undefined` are left out. In arrays, `undefined` and holes become `null`. A
  payload of `{ signal: undefined }` reaches Logic as `{}`, which is not the same as no payload.

### Local values

- `.value` is deeply read-only.
- `.set` on a component that has left does nothing, so a late result needs no check.
- A `set` made while a render is being prepared applies when that render reaches the screen. If the screen
  only skipped the frame, the change waits for the next one. If the render fails, the change is dropped
  and the last good picture stays.
- A cell holds a value only. To focus or edit the field bound to it, use its `useEditor()`; see
  [after a server error](inputs-and-forms.md#after-a-server-error).

### Element and editor handles

- `focus()` acts on the next frame. `reveal()` acts once the render your handler causes is on screen, inside
  the `<scroll>`s around the element. Both throw `VIEW_RENDER` while rendering.
- `box` read in a handler is the latest and renders nothing. Read while rendering, it renders the component
  again, one frame after each change.
- A call after the element has left does nothing; development builds log it.
- One handle holds one element (`VIEW_REF` for a second). A 2D `<canvas>` takes only `useCanvas()`, which
  also has `focus`, `reveal` and `box`; a `context="webgpu"` canvas takes `useElement()`. `useEditor()` goes
  only on an `<input>` or `<textarea>`. The wrong one is a type error, and `VIEW_REF` when it runs
  (`VIEW_CANVAS` on a `<canvas>`).
- Editor offsets count UTF-16 units. One that splits a character or lies outside the text throws
  `VIEW_INPUT`.
- An editor without focus keeps the selection for when it gets it; so does one the same handler opens.
- `replaceRange` changes a bound or `defaultValue` text at once, and a controlled one through `onChange`.
  In a focused editor it is one undo step, together with a `setSelection` that follows in the same handler.

### Timers

- A wait is at most 600000 ms (ten minutes), and a page has at most 64 pending (`VIEW_TIMER`). For a later
  deadline, keep the time in state or `data` and render `now >= deadline` with `useNow`.
- Repeating faster than 100 ms is motion: use a transition, `animate-*` or a canvas `paintFrame`. `after`
  called from a timer's callback also waits at least 100 ms.
- `useEvery` always calls the latest render's callback. A new `ms`, or `enabled` turning true, starts a full
  interval; other renders do not disturb it.
- A callback counts as a handler: if it throws, what it set before stays, and the error is reported as a
  handler's is.
- Timers also wait in the background and under a test's `still`. They go when the component goes; a call on
  the handle then does nothing, and development builds warn once.
- In tests, `screen.advance(ms)` runs each timer at its own time and renders between. `render(page, { now })`
  sets the clock.
- `useNow` gives milliseconds since 1970, rounded down to the step, and runs only while the page shows.

### Canceling

- An action takes `{ signal }` second, as `fetch` does: `actions.search({ q }, { signal })`, or
  `actions.refresh(undefined, { signal })` without a payload. `run(payload, { signal })` does the same.
- Aborting tells Logic to stop and rejects the call with your reason; on `run` it counts as a cancel. A
  signal already aborted sends nothing.
- `useAbortSignal()` aborts when the component leaves: the same signal on every render, a new one when it
  returns. Combine it with your own: `AbortSignal.any([unmount, mine.signal])`.
- `AbortController` and `AbortSignal` are global and work as on the web: `abort(reason?)`, `aborted`,
  `reason`, `throwIfAborted()`, `addEventListener('abort', fn, { once, signal })`, `AbortSignal.abort` and
  `AbortSignal.any`. `AbortSignal.timeout(ms)` differs: it waits while the page is hidden, takes ten minutes
  at most and uses one of the page's 64 timers until it fires.
- An abort listener that throws fails like a handler.
- `isLxError(e, 'E_ABORT')` recognizes every cancel. The error is named `AbortError`.

### Errors from Logic

- `error` is an `LxError`: `{ name, code, message }`, with `reason` and `data` if Logic gave them. An awaited
  action rejects with the same. If a handler does not catch it, it goes to the page log, as does the failure
  of an action used as a handler.
- Check with `isLxError(e, 'E_NOT_FOUND')`, never with `instanceof`.
- Logic fails with `throw new LxError(message, { code, data })`. Any other throw, or a failure in the View,
  has the code `E_INTERNAL`.
- Declare your own codes in Logic: `definePage({ errors: type<{ OUT_OF_STOCK: { sku: string } }>(), … })`.
  They are upper snake case and do not start with `E_`, `BRIDGE_` or `VIEW_`; in a development build
  another form throws `E_INVALID_ARG` at the `new`.
- With `View<typeof page>`, `isLxError(buy.error, 'OUT_OF_STOCK')` then types `buy.error.data`, and a code the
  page cannot fail with does not compile. An error you catch yourself has no type.
- `errorText` chooses its words by `reason` if it has words for that, otherwise by `code`.
- Checking `status` narrows the rest: under `'done'` the `value` is not `null` (on a stream, `result`), and
  under `'failed'` there is an `error`.

### Read, stream and channel states

`useRead` compares `params` as JSON. A prop that takes an action to read has the type
`View['actions']['find']`, or `CallAction<[id: string], User>`.

A stream's fields:

| `status` | `pending` | `value` | `result` |
| --- | --- | --- | --- |
| `pending`: called, nothing yet | `true` | the previous call's last item, or `null` | `null` |
| `streaming`: items arriving | `true` | this call's latest item | `null` |
| `done` | `false` | the last item, or `null` if none came | the return value |
| `failed`, `canceled` | `false` | the last item that came, or `null` | `null` |

- `run` on a stream resolves for the whole call: `{ ok: true, value }` holds the return value, not an item. A
  failure, a `cancel()` or a newer `run` gives `{ ok: false, error }`, the last two with `E_ABORT`.
- A new `run` cancels the stream before it, and late items of the old one are ignored.
- On `useRead`, `stale` stays true until the new stream's first item, or its end if it has none. `useAction`
  clears `value` at each `run`, so it has no `stale`.
- For an ordinary action that returns nothing, `run` resolves with a `value` of `null`.
- With `onData`, `result` and what `run` resolves to stay the same.

A channel's `status` is `closed`, `connecting`, `connected` or `failed`:

- `send` throws `BRIDGE_STREAM_CLOSED` unless it is connected.
- A channel you `close()` stays closed when the component renders again.
- In Logic, `channel.onData` receives what the View sends. `channel.close({ code, message })` ends it as
  failed. `closed` settles once with `{ error? }` when either side ends it, and never rejects.

### Leaving

- Several `useConfirmLeave` guards answer newest first, and all must agree. `error` is set if the host could
  not install the guard.
- The newest `useBackHandler` wins. It never catches Home, and an open dialog or popover takes Back first.
- A page that has left the stack loses its local state and renders afresh if it is shown again. Until then a
  test can still read its last picture, but not act on it
  ([data-testid](pages-and-components.md#data-testid)).

### When a component unmounts

Whatever its hooks started ends with it. Calls are canceled and Logic is told, channels close, timers stop,
`useAbortSignal()` aborts, and guards, back handlers and key commands stop listening. `useLocal` and `useRef`
start from their first value when it returns.

A handler that continues after an `await` needs no "still mounted" check. Hook methods then do nothing and do
not throw; those that return a promise settle with `E_ABORT` (`run` resolves `{ ok: false }`), and a
development build warns once. A handler that rejects with `E_ABORT` is not reported. The one exception is
`send` on a closed channel, which throws `BRIDGE_STREAM_CLOSED`.

### What the View has and has not

There is no `lx`, DOM, storage, `XMLHttpRequest`, `WebSocket` or `crypto` in the View. That work belongs in
Logic, which sends the result as `data`, an action's answer, a stream or a channel.

These work as on the web:

- `setTimeout`, `setInterval`, `requestAnimationFrame` and `queueMicrotask`. They end with the page, except
  timers started at the top level of a file. While the page is hidden, timers run at most once a second and
  `requestAnimationFrame` waits. In a component prefer `useTimer` and `useEvery`, which also end with the component and stop while the page is
  hidden. Started while rendering, `setTimeout` starts again with every render; in a component or a hook the
  build warns (`VIEW_PERF`).
- `fetch`, for `GET` and `HEAD` only and up to 64 MiB. The answer arrives whole, not as a stream. It reads files of your lxapp, such as a 3D model,
  `lx://` files and web addresses the lxapp may reach. Load what the page shows as data through Logic.
- `performance.now()`, `Blob`, `createImageBitmap` and `OffscreenCanvas`.
- `AudioContext`, for game sound. Create it in a handler, not at the top level of a file. It is silent while the
  page is hidden.

A render that takes too long is kept, with a warning (`VIEW_OVERRUN`). Only a script that does not stop ends
the page (`VIEW_TIMEOUT`), which loads again when it is next shown.
