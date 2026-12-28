# Lists and scrolling

```tsx data={"messages":[{"id":"m1","text":"Hi"},{"id":"m2","text":"Hello there"}],"hasMore":true}
import { List, useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const messages = data.messages;
  return (
    <page>
      <List
        items={messages}
        getKey={message => message.id}
        renderItem={message => <Bubble text={message.text} />}
        anchor="end"
        scrollEdgeAction={({ edge, at }) => { if (edge === 'start' && at && data.hasMore) actions.loadOlder(); }}
        className="grow px-4 gap-2 overscroll-contain"
      />
    </page>
  );
}

function Bubble({ text }: { text: string }) {
  const expanded = useLocal(false);
  return (
    <button onClick={() => expanded.set(!expanded.value)} className="self-start rounded-2xl bg-surface-sunken text-text px-3 py-2">
      <text className={expanded.value ? 'text-sm' : 'text-sm line-clamp-3'}>{text}</text>
    </button>
  );
}
```

Its Logic, `index.ts`:

```ts
import { definePage } from '@lingxia/logic';

type Message = { id: string; text: string };

export default definePage({
  data: { messages: [] as Message[], hasMore: true },
  actions: page => ({
    async loadOlder() {
      const older: Message[] = [{ id: `m${page.data.messages.length}`, text: 'An older message' }];
      page.update(d => { d.messages.unshift(...older); d.hasMore = false; });
    },
  }),
});
```

## `<scroll>`

`<scroll>` scrolls its content along one axis: vertically by default, horizontally with
`overflow-x-auto`. Its children lay out as a column; put a `<view className="flex-row">` inside a horizontal scroll.

```tsx
export function render() {
  const chips = ['All', 'Unread', 'Mentions', 'Files', 'Links', 'Pinned'];
  return (
    <page className="py-4 gap-3">
      <scroll className="overflow-x-auto">
        <view className="flex-row gap-2 px-4">
          {chips.map(chip => <button key={chip} onClick={() => {}} className="rounded-full bg-accent-solid px-3 py-1 text-sm text-on-accent-solid">{chip}</button>)}
        </view>
      </scroll>
      <scroll className="grow">
        <view className="px-4 gap-2">
          {Array.from({ length: 30 }, (_, i) => <text key={String(i)} className="text-sm">Row {i + 1}</text>)}
        </view>
      </scroll>
    </page>
  );
}
```

- A `<scroll>` directly in `<page>` fills the remaining height. Elsewhere give it a height, `max-h-*` or `grow`.
- The scroll position belongs to the scroll's identity and survives re-renders.
- `scrollEdgeAction({ edge, at })` is an action, not an `on…` handler: the scroll waits on the Promise it may return. It reports edges as state: both edges once on mount, then an edge each
  time the content reaches (`at: true`) or leaves it, on the frame that shows it.
  Load more on `at: true` at the end; drive a header shadow or a "back to top" button from it.
  A layout that changes the content's extent (rows added, removed or resized) reports `at: true`
  again for an edge the scroll is still at, with `reason: 'layout'`, at most once a frame; a load that
  changes nothing reports nothing, so it cannot loop. Return the load's Promise from the handler: while
  it is pending its edge is not reported again, and when it settles the edge is reported once if the
  content changed meanwhile and the scroll is still there, so a load that brought too few rows to
  scroll asks again. `reason` is `'scroll'` only when the reader's scrolling made the change, including
  a snap settling after it and a reveal of the focus they moved by key; the mount, content changes and
  the page's own moves (`anchor`, `scrollToIndex`, `scrollToEnd`, a reveal it asked for) say `'layout'`, so a "follow
  the newest message" state stops only when the reader scrolls away. A test's scroll counts as the
  reader's.
- `onVisibleChange({ items, current, timeStamp })` lists the children on screen in order: each element
  with an `id` whose nearest scroll this is (a `<List>`'s rows by key, with `index`), with `ratio` (the
  share shown) and `top` (its start from the viewport's, in px). `current` is the last child at or
  past the top, else the first. While the scroll moves it fires only when the set, `current`, or a ratio
  by a quarter step changes; once the scroll rests it fires again with exact values. Use it for a
  table of contents, a reading position, or a "seen" mark.
- In RTL a horizontal scroll starts at its inline start (the right edge) and advances leftward.
- A gesture moves the innermost scroll under the finger on its axis; leftover distance passes to the next
  ancestor on the same axis. `overscroll-contain` or `overscroll-none` keeps it in this scroll.
- `sticky` children stick within the scroll ([Layout](layout.md)).

`reveal(id)`, called in a handler, scrolls the element with that `id` into view inside its
`<scroll>`s once the handler's render is on screen. It moves no further than needed and does
nothing for an id no element has. A `useElement()` handle's `reveal()` does the same for the element
it is attached to. A list moves with its `anchor`, or a `useList()` handle's `scrollToIndex`.

### Snapping

`snap-y` (or `snap-x`) on a `<scroll>` or `<List>` and `snap-start`, `snap-center` or `snap-end` on its
children make it settle on a child: when a finger, wheel or fling stops, the region eases to the nearest
point (at once under reduced motion). Every snap is mandatory; `snap-mandatory` is accepted and
`snap-proximity` is refused.

## Virtual lists

`<List>` renders only the rows near the viewport, so it handles long and growing data. Rows are
created by index as they approach the viewport and dropped when they leave it.

| Prop | Meaning |
| --- | --- |
| `items` | the data, up to 100 000 items |
| `getKey(item, index)` | a unique string per item, at most 256 bytes |
| `renderItem(item, index)` | the row element |
| `getItemHeight(item, index)` | optional fixed row height; rows are measured otherwise |
| `anchor` | where the list opens and rests (below) |
| `ref` | a `useList()` handle, to move it from a handler (below) |
| `scrollEdgeAction` | edge arrivals and departures, as on `<scroll>` |
| `onVisibleChange` | the rows on screen, by key, as on `<scroll>` |

Give a list a bounded height, as a `<scroll>`: it fills `<page>`, or takes `flex-1` in a column of
bounded height, `h-*` or `max-h-*`. A list that grows to fit its rows inside a `<scroll>` still renders
only the rows near the screen, but never scrolls itself, so `anchor` and its scroll edges do nothing;
the runtime warns once with `VIEW_LIST_UNBOUNDED`.

`gap-*` separates rows; padding pads the whole list. Lists scroll vertically only. Rows are their
item's sibling index for `first:`, `last:`, `odd:` and `even:`, counted over the whole list.

### Keys and row state

Keys let a row keep its local state and resources through inserts, removals and reorders, including
while it is scrolled out of view. Removing an item from `items` releases its state. Duplicate keys fail
(`VIEW_LIST`). All keys of a page together may take 256 KiB. The row with the focus stays rendered
while it is scrolled away, so typing in it goes on.

Hooks may sit directly in `renderItem`: their state follows the item's key.

A long list costs nothing per row on a render that passes the same frozen `items` array: its keys are
read once. `Object.freeze` an array the View builds; Logic data is frozen, but each data update brings new
arrays. A mutable array is keyed again on every render.

### Anchors

`anchor` is where the list rests:

- `anchor="end"` opens at the last row and, while at its end, stays there as rows arrive, grow or are
  measured. Moved away from it, by the reader, a `scrollToIndex`, a glide to another row or a reveal of a
  row above, it holds the row in view, and follows again once it is back at its end.
- `anchor={{ index, align: 'start' | 'end' }}` brings row `index` to the top or bottom of the viewport,
  and again each time the value changes.

To keep a chat at its newest message, give the list `anchor="end"`, as in the first example. An index
anchor moves the list every time its value changes, so it drags a reader further up down on each message.
Jumping far away does not render the rows in between.

To move the list from a handler, attach a `useList()` handle with `ref` and call
`scrollToIndex(index, { align, durationMs })` or `scrollToEnd({ durationMs })`. Either moves once, with
the frame of the render the handler causes, counting that render's rows: past the last row it goes to the
last, an empty list stays, and the same row again moves it again. Neither changes where the list rests:
after `scrollToEnd` an `anchor="end"` list follows again. With `durationMs` it glides there instead of
jumping; the scroll runs natively, so rows render only as they come into view, a finger or wheel on the
list, a later jump, a reveal or a snap stops it, and reduced motion jumps.

```tsx
import { List, useList } from '@lingxia/view';

const rows = Object.freeze(Array.from({ length: 500 }, (_, i) => `Row ${i + 1}`));

export function render() {
  const list = useList();
  return (
    <page>
      <button onClick={() => list.scrollToIndex(0, { durationMs: 300 })} className="px-4 py-2">
        <text>Back to top</text>
      </button>
      <List ref={list} items={rows} getKey={row => row} renderItem={row => <text className="px-4 py-2">{row}</text>} className="grow" />
    </page>
  );
}
```

A list anchored to its end (`anchor="end"`, or its last row with `align: 'end'`) that is showing its end
keeps showing it when its height changes: the keyboard opening, a rotation, a composer growing under it.
One scrolled away from its end keeps its place.

Automation reaches rows that are not drawn: a `data-testid` query finds an off-screen row of a `<List>` (the
first 2000 rows) as attached and visible outside the viewport, as a WebView DOM does, and acting on it scrolls the list there from the rows'
estimated heights. Its text and attributes are readable once it draws.

## Pull to refresh

Pull to refresh belongs to the host. Enable it in the View's `config` and handle it in Logic:

```ts
export const config = { pullToRefresh: true } satisfies PageConfig;
```

```ts
export default definePage({
  data: { items: [] as string[] },
  setup: page => ({
    async onRefresh() {
      const items = await load();
      page.update(d => { d.items = items; });
    },
  }),
});
```

The host draws the indicator and moves the page; the View only renders the new data.
