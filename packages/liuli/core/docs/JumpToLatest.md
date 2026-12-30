<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# JumpToLatest

Back to the newest message. Status: preview.

```ts
import { useFollowLatest, JumpToLatest } from '@liulidesign/core/JumpToLatest';
```

Following is the List's own: `useFollowLatest(items, getKey)` gives it `anchor="end"`, so it stays at its end as rows arrive, grow or are measured, holds the reader's row once they scroll up, and follows again once it is back at its end. The hook reports whether the List is at its end and counts the rows that arrived since it left; spread its `list` onto the List. JumpToLatest shows only while the List is away from its end: a round button at the end corner over the bottom of the conversation that goes back to the newest message, with the count of messages that arrived meanwhile on its corner. Put it after the List in the box that holds both. Pass a `scrollEdgeAction` option to hear the edges too, such as the start to load older messages. A different conversation is a different list: key it by its thread.

## Examples

### A conversation that follows new messages, with the button while reading up

```tsx
import { List, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { MessageBubble } from '@liulidesign/core/MessageBubble';
import { JumpToLatest, useFollowLatest } from '@liulidesign/core/JumpToLatest';

const opening = Array.from({ length: 24 }, (_, index) => ({ id: `m${index + 1}`, mine: index % 3 === 2, text: index % 3 === 2 ? `Noted, item ${index + 1}.` : `Packing list item ${index + 1}: ${['tent', 'stove', 'rain jackets', 'torch'][index % 4]}` }));

/** A conversation longer than its box: scroll up and the button appears; messages that arrive meanwhile are counted on it. */
export function Follow() {
  const messages = useLocal(opening);
  const list = messages.value;
  const scroll = useFollowLatest(list, message => message.id);
  const arrive = () => messages.set([...list, { id: `m${list.length + 1}`, mine: false, text: `New message ${list.length + 1}` }]);
  return (
    <view className="gap-3">
      <view className="h-80 overflow-hidden rounded-container border border-line bg-canvas">
        <List
          {...scroll.list}
          aria-label="Messages"
          renderItem={message => <MessageBubble side={message.mine ? 'end' : 'start'} text={message.text} className="pb-1" data-testid={`message-${message.id}`} />}
          className="grow basis-0 min-h-0 px-3 pt-3"
          data-testid="messages"
        />
        <JumpToLatest scroll={scroll} data-testid="latest" />
      </view>
      <Button label="A message arrives" size="sm" onClick={arrive} className="self-start" data-testid="arrive" />
    </view>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `scroll` (required) | `JumpToLatestScroll` |  | The List's `useFollowLatest`. |
| `count` | `number` |  | How many are new, on the badge and in the default label, for a count of its own, such as unread messages only. Defaults to `scroll.unseen`. |
| `label` | `string` |  | The button's name. Defaults to "Jump to the latest message" in the page's language, with the count of new ones. |
| `glass` | `boolean` | `false` | Draws the floating button in Liquid Glass over scrolling messages. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## FollowLatest props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `list` (required) | `{ items: readonly T[]; getKey: (item: T, index: number) => string; ref: ListHandle; anchor: "end"; scrollEdgeAction: (event: ScrollEdgeEvent) => void \| Promise<unknown>; }` |  | Spread onto the List. |
| `atEnd` (required) | `boolean` |  | The List is at its end; true when empty. |
| `unseen` (required) | `number` |  | Rows that arrived since it left the end. |
| `jumpToLatest` (required) | `(options?: { durationMs?: number \| undefined; } \| undefined) => void` |  | Goes to the newest row; the List follows from there. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<button>` | yes | The round button on an opaque raised fill with the floating shadow, over the conversation at its end corner. |
| count | `<text>` | no | How many messages arrived out of view, on the button's corner; 99+ past 99. |

## What an app may override

- `className`: classes merged after the component's own, so they win.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--shadow-raised`.
- Color roles it paints with, set by the theme: `accent`, `focus`, `line`, `line-strong`, `on-accent`, `surface-raised`, `text`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Enter or Space: Scrolls to the newest message.
- Press target: md 40 px.
- Its name says how many messages are new, so the count is not only seen.
- It leaves the tree at the newest message, so it is never a stop that does nothing.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| arrow | `text` on `surface-raised` | 4.5:1 | 16.26:1 | 11.83:1 |
| count | `on-accent` on `accent` | 4.5:1 | 5.62:1 | 7.12:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use the hook with every List that grows while it is read: a conversation, a streamed answer, a log.
- Don't: Scroll the reader down when a message arrives while they read further up; the count tells them.

## Limits

- It counts rows, not unread messages; a list with read state counts those itself and passes `count`.

Related: MessageBubble, Composer, LogStream.
