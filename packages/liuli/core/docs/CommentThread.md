<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# CommentThread

A discussion on one thing, its replies, and resolving it. Status: preview.

```ts
import { CommentThread, CommentPin, CommentLayer } from '@liulidesign/core/CommentThread';
```

CommentThread holds a discussion on one thing: the opening comment and its replies in order, each with its author's face, name and time. With `onReply` it ends in a field for a reply; with `onResolvedChange` it can be resolved, which folds it to its opening comment and how many replies it has, and reopened. CommentPin marks a thread's place on a picture or a page with the face of who opened it, and CommentLayer lays pins over the picture and, with `onPlace`, takes a tap to start a comment there.

## Examples

### Reply, resolve, and each comment's menu

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { IconButton } from '@liulidesign/core/IconButton';
import { CommentThread, type CommentAuthor, type CommentData } from '@liulidesign/core/CommentThread';

const now = '2026-03-04T14:15';
const ana: CommentAuthor = { name: 'Ana Lima', hue: 2 };
const opening: CommentData[] = [
  { id: 'c1', author: ana, at: '2026-03-04T09:40', text: 'The headline wraps to three lines on a phone. Can we shorten it to fit on two?' },
  { id: 'c2', author: kai, at: '2026-03-04T11:05', text: 'Trying "Plan the week together" in the next draft.', isEdited: true },
  { id: 'c3', author: lee, at: '2026-03-04T14:02', text: 'Works for me; keep the subtitle as it is.' },
];

/** A thread: reply in the field, resolve it once settled, and each comment's own menu at the end of its line. */
export function Thread() {
  const comments = useLocal<readonly CommentData[]>(opening);
  const isResolved = useLocal(false);
  return (
    <Said>
      {say => (
        <CommentThread
          label="Comments on the headline"
          comments={comments.value}
          now={now}
          isResolved={isResolved.value}
          onResolvedChange={isResolved.set}
          onReply={text => comments.set([...comments.value, { id: `c${comments.value.length + 1}`, author: ana, at: now, text }])}
          renderActions={comment => <IconButton icon="more" label={`More for ${comment.author.name}'s comment`} variant="ghost" size="sm" onClick={() => say(`Menu for ${comment.id}`)} />}
          data-testid="thread"
        />
      )}
    </Said>
  );
}
```

### Resolved: folded, with a way to reopen

```tsx
import { useLocal } from '@lingxia/view';
import { CommentThread, type CommentData } from '@liulidesign/core/CommentThread';

const now = '2026-03-04T14:15';
const opening: CommentData[] = [
  { id: 'c1', author: ana, at: '2026-03-04T09:40', text: 'The headline wraps to three lines on a phone. Can we shorten it to fit on two?' },
  { id: 'c2', author: kai, at: '2026-03-04T11:05', text: 'Trying "Plan the week together" in the next draft.', isEdited: true },
  { id: 'c3', author: lee, at: '2026-03-04T14:02', text: 'Works for me; keep the subtitle as it is.' },
];

/** Resolved: folded to its opening comment and how many replies it has, with a way to reopen it. */
export function Resolved() {
  const isResolved = useLocal(true);
  return <CommentThread label="Comments on the headline" comments={opening} now={now} isResolved={isResolved.value} onResolvedChange={isResolved.set} data-testid="resolved" />;
}
```

### Pins on a picture, each opening its thread

```tsx
import { useLocal } from '@lingxia/view';
import { Said } from '../example';
import { CommentLayer, CommentPin, CommentThread } from '@liulidesign/core/CommentThread';

const now = '2026-03-04T14:15';
const pins = [
  { id: 'p1', author: ana, x: 0.3, y: 0.32, replies: 2, comments: opening },
  { id: 'p2', author: lee, x: 0.72, y: 0.64, replies: 0, comments: [{ id: 'd1', author: lee, at: '2026-03-04T13:20', text: 'Is this the final crop? The horizon sits a little high.' }] },
  { id: 'p3', author: kai, x: 0.58, y: 0.2, replies: 1, isResolved: true, comments: [
    { id: 'e1', author: kai, at: '2026-03-03T16:10', text: 'Brighten the sky a touch.' },
    { id: 'e2', author: ana, at: '2026-03-03T17:30', text: 'Done in the new export.' },
  ] },
];

/** Pins on a picture: a tap on one opens its thread below, a tap on the picture says where a new one would go. */
export function Pins() {
  const chosen = useLocal<string | null>('p1');
  const open = pins.find(pin => pin.id === chosen.value);
  return (
    <Said>
      {say => (
        <view className="self-stretch gap-3">
          <CommentLayer
            pins={pins.map(pin => (
              <CommentPin key={pin.id} author={pin.author} x={pin.x} y={pin.y} replies={pin.replies} isResolved={pin.isResolved} isChosen={pin.id === chosen.value}
                onClick={() => chosen.set(pin.id === chosen.value ? null : pin.id)} data-testid={`pin-${pin.id}`} />
            ))}
            onPlace={({ x, y }) => say(`New comment at ${Math.round(x * 100)}%, ${Math.round(y * 100)}%`)}
            data-testid="photo"
          >
            <image src="public/photos/photo-1.png" alt="Draft of the hero picture" className="w-full h-60 rounded-container object-cover" />
          </CommentLayer>
          {open && <CommentThread label={`Comments by ${open.author.name}`} comments={open.comments} now={now} isResolved={open.isResolved} onReply={text => say(`Replied: ${text}`)} data-testid="pinned" />}
        </view>
      )}
    </Said>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The thread's accessible name: "Comments on the header image". |
| `comments` (required) | `readonly CommentData[]` |  | The opening comment, then its replies in order. |
| `now` | `string` |  | The minute now, for times written as "5 minutes ago". By default the device's. |
| `isResolved` | `boolean` | `false` | Folds the thread to its opening comment and how many replies it has. |
| `onResolvedChange` | `((isResolved: boolean) => void)` |  | Gives the thread a Resolve button, and a Reopen button once resolved. |
| `onReply` | `((text: string) => void)` |  | Gives the thread a field for a reply; runs with its text, trimmed. |
| `renderActions` | `((comment: CommentData) => Child)` |  | What a comment offers its reader at the end of its line: an IconButton, or a Menu to edit or delete it. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the thread; a comment is `<id>-comment-<comment id>`, the buttons `<id>-resolve` and `<id>-reopen`, the reply field `<id>-reply`. |

## CommentData props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` (required) | `string` |  |  |
| `author` (required) | `CommentAuthor` |  |  |
| `at` (required) | `string` |  | When it was posted, in the page's wall time: `YYYY-MM-DDTHH:mm`. |
| `text` (required) | `string` |  |  |
| `isEdited` | `boolean` | `false` | Changed after it was posted. |

## CommentAuthor props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `name` (required) | `string` |  |  |
| `src` | `string` |  | A picture of them; without it, their initials. |
| `hue` | `Hue` |  |  |

## CommentPin props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `author` (required) | `CommentAuthor` |  | Who opened the thread: their face marks the place. |
| `x` (required) | `number` |  | Where it sits, as shares of the picture's width and height from its top left: 0 to 1. |
| `y` (required) | `number` |  |  |
| `replies` | `number` | `0` | How many replies the thread has, read with the pin. |
| `isChosen` | `boolean` | `false` | The pin of the thread open beside the picture. |
| `isResolved` | `boolean` | `false` |  |
| `onClick` | `(() => void)` |  |  |
| `data-testid` | `string` |  |  |

## CommentLayer props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `children` (required) | `Child` |  | What the comments are on: a picture, a page drawn at its own size. |
| `pins` | `Child` |  | CommentPins, placed over it. |
| `onPlace` | `((place: { x: number; y: number; }) => void)` |  | Makes a tap on the picture start a comment there; runs with the place as shares of its width and height. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the layer; the area that takes a tap is `<id>-target`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The thread, a group named by `label`. |
| comments | `<view>` | yes | The comments, a list in the order they were posted. |
| comment | `<view>` | yes | A comment: its author's face, name, time and text, and the app's `actions` at the end of its line. |
| folded | `<view>` | no | Once resolved: the opening comment on one line, how many replies there are, and Reopen. |
| layer | `<view>` | no | CommentLayer: the picture, the area that takes a tap with `onPlace`, and the pins over it. |
| pin | `<button>` | no | CommentPin: a button with the author's face, centred on its place. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- `className` on CommentLayer: classes merged after the recipe's, so they win.
- The recipe, `commentThreadRecipe` from `@liulidesign/core/CommentThread/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-body`, `--shadow-raised`, `--radius-container`.
- Colour roles it paints with, set by the theme pack: `accent-solid`, `focus`, `line`, `success`, `surface`, `surface-sunken`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from CommentPin isChosen).
- Tab: To each comment's actions, Resolve, then the reply field and its send button.
- Enter or Space on Resolve or Reopen: Runs onResolvedChange; focus moves to the button that takes its place.
- Enter or Space on a pin: Runs onClick.
- A pin is read as whose comment it is and how many replies it has.
- Starting a comment at a place on the picture is by pointer; give keyboard users another way to comment, such as a button that starts one on the whole picture.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| comment text | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| time | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Open the chosen pin's thread beside or below the picture, so the picture stays in view.
- Do: Put edit and delete for one's own comments in `renderActions`, as a Menu.
- Don't: Nest replies to replies: a thread is flat, as people read it.
- Don't: Use it for a conversation with an assistant; use MessageBubble and Composer.

## Limits

- A pin's place is a share of the picture's width and height; a picture that is cropped differently moves its pins with it.

Related: Composer, Avatar, Timestamp, MessageBubble.
