<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Outline

A page's headings as a contents list that moves the reader and shows each section's progress. Status: preview.

```ts
import { Outline } from '@liulidesign/core/Outline';
```

Outline lists a page's headings, indented by level. Pressing one scrolls its element, found by `id`, to the top of its scroll; pass the scroll's `onVisibleChange` `current` as `value` and the tint follows the reading. An app can mark each section done, in progress or locked, as a course does. A Jinshu reader feeds it with `extractOutline(doc)` and its nav handle.

## Examples

### Beside the page it moves

```tsx
import { useLocal, useView } from '@lingxia/view';
import { Outline, type OutlineItem } from '@liulidesign/core/Outline';

const items: readonly OutlineItem[] = [
  { id: 'first-day', level: 2, label: 'Your first day' },
  { id: 'first-week', level: 2, label: 'Your first week' },
  { id: 'accounts', level: 3, label: 'Accounts to request' },
  { id: 'first-month', level: 2, label: 'Your first month' },
];
const body: Record<string, string> = {
  'first-day': 'Collect your badge at reception and set up your laptop with IT. Your manager walks you round the floor before lunch.',
  'first-week': 'Meet your team, read the handbook and pick a starter task from the board.',
  accounts: 'Email, chat, the code host and the design library. Each takes a day to come through.',
  'first-month': 'Ship your starter task and book a check-in with your manager for the end of the month.',
};

/** Beside the page it moves (above it on a phone): pressing a heading scrolls there, and the tint follows the reading. */
export function OnThisPage() {
  const current = useLocal<string | null>('first-day');
  const isSide = useView().env.sizeClass === 'regular';
  return (
    <view className={isSide ? 'flex-row items-start gap-6' : 'gap-4'}>
      <Outline items={items} bind={current} title="On this page" className={isSide ? 'w-48 shrink-0' : undefined} data-testid="outline" />
      <scroll onVisibleChange={event => { const at = event.current ?? event.items[0]?.id; if (at !== undefined) current.set(at); }} className="grow min-w-0 h-60" data-testid="page">
        <view className="gap-3 pb-40">
          {items.map(item => (
            <view key={item.id} className="gap-1">
              <text id={item.id} role="heading" aria-level={item.level} className={item.level === 2 ? 'text-callout font-semibold text-text' : 'text-body font-semibold text-text'}>{item.label}</text>
              <text className="text-body text-muted">{body[item.id]}</text>
            </view>
          ))}
        </view>
      </scroll>
    </view>
  );
}
```

### With each section's progress

```tsx
import { useLocal } from '@lingxia/view';
import { Outline, type OutlineItem } from '@liulidesign/core/Outline';

const items: readonly OutlineItem[] = [
  { id: 'first-day', level: 2, label: 'Your first day' },
  { id: 'first-week', level: 2, label: 'Your first week' },
  { id: 'accounts', level: 3, label: 'Accounts to request' },
  { id: 'first-month', level: 2, label: 'Your first month' },
];

/** A course's sections, each done, in progress or locked. */
export function Progress() {
  const current = useLocal<string | null>('first-week');
  return <Outline items={[{ id: 'basics', level: 1, label: 'Basics' }, ...items, { id: 'blank', level: 3, label: '' }]} value={current.value} onChange={id => current.set(id)} status={{ 'first-day': 'done', 'first-week': 'current', accounts: 'locked' }} data-testid="course" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `bind` | `Local<string \| null>` |  | A View-local cell holding the heading being read; a press writes it, and the scroll's `onVisibleChange` can too. |
| `value` | `string \| null` | `null` | The heading being read, tinted: the `current` of the scroll's `onVisibleChange`. `null` while none is. |
| `onChange` | `((id: string) => void)` |  | Runs with a pressed heading's id, after it is scrolled into view. |
| `items` (required) | `readonly OutlineItem[]` |  | The page's headings, in order. |
| `status` | `Readonly<Record<string, OutlineSectionStatus>>` |  | Each section's progress by heading id: `done`, `current` or `locked`, shown at the row's end. |
| `title` | `string` |  | The outline's heading and accessible name. Defaults to "Contents" in the page's language. |
| `isTitleHidden` | `boolean` | `false` | Hides the drawn title, for a sheet or popover that already shows one; it stays the accessible name. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the root; each heading gets `<testid>-<id>`. |

- `bind` | `value` + `onChange`: props from one side only.

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | A group named by `title`. |
| title | `<text>` | yes | The list's heading: "Contents" in the page's language unless `title` is set. |
| item | `<button>` | yes | A heading, indented by its level; the one being read is tinted in accent. |
| itemText | `<text>` | yes | The heading's text on one line, or "(Untitled)" for an empty heading. |
| status | `<text>` | no | With `status`: a tick for done, a dot for in progress, a ring for locked. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `outlineRecipe` from `@liulidesign/core/Outline/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-soft`, `success`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: title.
- Description: none.
- Each heading is a button named by its text, followed by its status in words when it has one; the status mark itself is hidden.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| heading | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |
| nested heading | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| heading being read | `accent` on `accent-soft` | 4.5:1 | 4.93:1 | 5.02:1 |
| done | `success` on `canvas` | 3:1 | 4.96:1 | 8.40:1 |
| locked | `text-muted` on `canvas` | 3:1 | 5.50:1 | 7.33:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Give each heading on the page the `id` its item names, and pass the scroll's `onVisibleChange` `current` as `value`.
- Do: Put it in a side column on a wide screen, and behind a Contents button on a phone.
- Don't: Use it for a page with one or two headings; there is nothing to move between.

## Limits

- A heading inside a `<List>` row that is not rendered has no element to scroll to; move the list with its `anchor` in `onChange`.
- A locked section stays pressable; the app decides what opening it does.

Related: NavList, Popover, JinshuView.
