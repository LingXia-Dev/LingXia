# Lists and scrolling

Use `<scroll>` for content that is taller or wider than its place, and `<List>` for many rows. This page
is a chat that loads older messages when you scroll up:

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
        scrollEdgeAction={({ edge, at }) => {
          if (edge === 'start' && at && data.hasMore) actions.loadOlder();
        }}
        className="grow px-4 gap-2 overscroll-contain"
      />
    </page>
  );
}

function Bubble({ text }: { text: string }) {
  const expanded = useLocal(false);
  return (
    <button
      onClick={() => expanded.set(!expanded.value)}
      className="self-start rounded-2xl bg-surface-sunken text-text px-3 py-2"
    >
      <text className={expanded.value ? 'text-sm' : 'text-sm line-clamp-3'}>
        {text}
      </text>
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
      const older: Message[] = [
        { id: `m${page.data.messages.length}`, text: 'An older message' },
      ];
      page.update(d => {
        d.messages.unshift(...older);
        d.hasMore = false;
      });
    },
  }),
});
```

## Scroll a page or a row

`<scroll>` scrolls up and down. With `overflow-x-auto` it scrolls sideways; put the items in a `flex-row`
inside:

```tsx
export function render() {
  const chips = ['All', 'Unread', 'Mentions', 'Files', 'Links', 'Pinned'];
  return (
    <page className="py-4 gap-3">
      <scroll className="overflow-x-auto">
        <view className="flex-row gap-2 px-4">
          {chips.map(chip => (
            <button
              key={chip}
              onClick={() => {}}
              className="rounded-full bg-accent-solid px-3 py-1 text-sm
                text-on-accent-solid"
            >
              {chip}
            </button>
          ))}
        </view>
      </scroll>
      <scroll className="grow">
        <view className="px-4 gap-2">
          {Array.from({ length: 30 }, (_, i) => (
            <text key={String(i)} className="text-sm">
              Row {i + 1}
            </text>
          ))}
        </view>
      </scroll>
    </page>
  );
}
```

Placed directly in `<page>`, a `<scroll>` fills the height that is left. Anywhere else, give it a height,
`max-h-*` or `grow`. `sticky` keeps a heading at the top while its section scrolls; see
[Layout](layout.md).

## Show a long list

A `<List>` builds only the rows near the screen, so it stays fast with thousands of them. Three props are
required:

| Prop | Meaning |
| --- | --- |
| `items` | the data, up to 100 000 items |
| `getKey(item, index)` | a unique string for each item, at most 256 bytes |
| `renderItem(item, index)` | the row, one element |

- A list needs a height, as a `<scroll>` does: placed directly in `<page>`, or with `flex-1` in a column
  of known height, `h-*` or `max-h-*`.
- `gap-*` puts space between rows, and padding goes around the whole list.
- The key keeps a row's state with its item, also while the row is off the screen or moves. Hooks may
  stand directly in `renderItem`. Two of the same key fail with `VIEW_LIST`.

## Load more at the end

`scrollEdgeAction` runs when the content reaches an edge or leaves it. Load when it reaches one, and
return the promise:

```jsx
<List
  items={items}
  getKey={item => item.id}
  renderItem={item => <Row item={item} />}
  scrollEdgeAction={({ edge, at }) => {
    if (edge === 'end' && at) return actions.loadMore();
  }}
/>
```

While the promise is pending, the same edge is not reported again. If the loaded rows were too few to
scroll, you are asked once more. It works on a `<scroll>` too, for instance to show a shadow under a
header or a "back to top" button.

## Keep a chat at the newest message

Give the list `anchor="end"`, as in the first example. It opens at the last row and stays there as
messages arrive. When someone scrolls up to read, it leaves them where they are. Back at the end, it
follows again.

It also stays at the end when its height changes: when the keyboard opens, the phone turns or the text
field under it grows.

## Go to a row

Attach a `useList()` handle and call it from a handler:

```tsx
import { List, useList } from '@lingxia/view';

const rows = Object.freeze(Array.from({ length: 500 }, (_, i) => `Row ${i + 1}`));

export function render() {
  const list = useList();
  return (
    <page>
      <button onClick={() => list.scrollToIndex(0, { durationMs: 300 })}
        className="px-4 py-2">
        <text>Back to top</text>
      </button>
      <List ref={list} items={rows} getKey={row => row}
        renderItem={row => <text className="px-4 py-2">{row}</text>}
        className="grow" />
    </page>
  );
}
```

`scrollToIndex(index, { align, durationMs })` goes to a row and `scrollToEnd({ durationMs })` to the end.
Without `durationMs` they jump.

In a `<scroll>`, use `reveal(id)`. It scrolls the element with that `id` into view, no further than
needed.

## Stop at each item

Put `snap-x` or `snap-y` on the `<scroll>` or `<List>`, and `snap-start`, `snap-center` or `snap-end` on
its children. Scrolling then always comes to rest on one of them. To know or set which one, use
`snapBind`: see [Swipe between pages](interaction.md#swipe-between-pages).

## Know what is on the screen

For a table of contents or a "seen" mark, use `onVisibleChange({ items, current })` on
a `<scroll>` or a `<List>`. `items` are the
children on screen, in order. `current` is the last one at or past the top, or else the first. Give the
children an `id`; a `<List>` uses its keys.

Each item has `id`, `ratio` (the part that shows) and `top` (px from the top of the view), and in a
`<List>` also `index`.

## Pull to refresh

The host draws this and moves the page. Turn it on in the View's `config`:

```ts
import type { PageConfig } from '@lingxia/view';

export const config = { pullToRefresh: true } satisfies PageConfig;
```

and load in Logic:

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

## Details

### Scrolling

- A `<scroll>` keeps its position when the page renders again.
- In a right-to-left page, a sideways scroll starts at the right and moves to the left.
- A gesture moves the innermost scroll under the finger on its axis. What is left over goes to the next
  scroll around it on that axis, unless you add `overscroll-contain` or `overscroll-none`.
- Every snap is mandatory. `snap-mandatory` is accepted and `snap-proximity` refused. The content eases
  to its place after a finger, a wheel or a fling, and jumps with reduced motion.
- `reveal(id)` is called in a handler and works once that handler's render is on screen. It does nothing
  for an unknown `id`. The `reveal()` of a `useElement()` handle does the same for its element. A row
  that a `<List>` has not built has no element: use `anchor` or `scrollToIndex`.

### When `scrollEdgeAction` runs

- Both edges are reported once when the scroll appears. Then each is reported when the content reaches it
  (`at: true`) or leaves it (`at: false`), with the frame that shows it.
- When rows are added, removed or resized and the scroll is still at an edge, that edge is reported
  again, at most once a frame. A load that changes nothing reports nothing, so it cannot loop.
- When a returned promise settles, the edge is reported once if the content changed meanwhile and the
  scroll is still there.
- `reason` is `'scroll'` only when the reader scrolled, which includes a snap after it and moving the
  focus by key. For the first report, changed content and your own moves (`anchor`, `scrollToIndex`,
  `scrollToEnd`, `reveal`) it is `'layout'`. So stop following the newest message only on `'scroll'`. A
  test's scroll counts as the reader's.

### When `onVisibleChange` runs

While the scroll moves, it runs when the set or `current` changes, or a `ratio` passes a quarter. At rest
it runs once more with exact values. It lists only elements whose nearest scroll is this one. The event
also has a `timeStamp`.

### `<List>`

- `getItemHeight(item, index)` gives rows a fixed height. Otherwise they are measured.
- A list scrolls only up and down.
- A list that grows with its rows inside a `<scroll>` still builds only the rows near the screen, but
  does not scroll itself. Its `anchor` and `scrollEdgeAction` then do nothing, and `VIEW_LIST_UNBOUNDED`
  warns once.
- `first:`, `last:`, `odd:` and `even:` count over the whole list.
- Removing an item drops its row's state. The row with the focus stays built while it is scrolled away,
  so typing in it goes on.
- All keys of a page together may take 256 KiB.
- The keys of a frozen array are read once, and a later render with the same array costs nothing per row.
  Use `Object.freeze` on an array you make in the View. Data from Logic is frozen, but each update brings
  new arrays. Other arrays are read again on every render.

### Where a list rests

- With `anchor="end"`, anything that moves the list from its end lets go: the reader, `scrollToIndex`, a
  smooth scroll to another row, or a reveal of a row above. It then holds the row in view.
- `anchor={{ index, align: 'start' | 'end' }}` brings a row to the top or the bottom, and again whenever
  the value changes. Do not use it for a chat: each new message would pull the reader down.
- A list anchored at its last row with `align: 'end'` also keeps its end in view when its height changes.
  One that is scrolled away keeps its place.
- Jumping far does not build the rows in between.

### Moving a list

- `scrollToIndex` and `scrollToEnd` move once, with the frame of the handler's render, and count that
  render's rows. They do not change where the list rests, but after `scrollToEnd` a list with
  `anchor="end"` follows again.
- An index past the last row goes to the last. An empty list stays. The same row again moves it again.
- With `durationMs` it scrolls smoothly, and rows are built as they come into view. A finger or a wheel,
  a later jump, a reveal or a snap stops it. With reduced motion it jumps.

### In tests

A `data-testid` finds a row that is not on the screen, among the first 2000. It counts as attached and
visible outside the viewport. Acting on it scrolls the list there. Its text and attributes can be read
once it is drawn.
