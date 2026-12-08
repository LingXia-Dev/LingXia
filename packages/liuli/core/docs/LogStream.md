<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# LogStream

A live log that follows new lines, filters by level and searches. Status: preview.

```ts
import { LogStream } from '@liulidesign/core/LogStream';
```

LogStream shows log lines in the fixed-width face, one row each with its time to the millisecond, its level and its source; warnings and errors tint their rows. ANSI colour codes in a line are drawn in the theme's colours. At the end it follows new lines; read further up and it holds still, with a button back to the latest. Above it, toggles filter by level, a search keeps the lines that match and marks the match, and pause holds new lines back until it is released. Append to `items` to grow it; it draws only the rows in view.

## Examples

### A build that keeps writing

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { LogStream } from '@liulidesign/core/LogStream';

const start = Date.UTC(2026, 0, 12, 9, 41, 3, 120);

/** A build that keeps writing: at the end the log follows new lines; read up and it holds, counting what arrives. */
export function Live() {
  const count = useLocal(24);
  return (
    <view className="gap-3">
      <LogStream label="Build output" items={entriesOf(count.value)} data-testid="build" />
      <Button label="Write 4 lines" size="sm" onClick={() => count.set(count.value + 4)} className="self-start" data-testid="write" />
    </view>
  );
}
```

### Without the toolbar or times

```tsx
import { LogStream } from '@liulidesign/core/LogStream';

/** Without the toolbar or times: a short output shown as it was printed. */
export function Plain() {
  return <LogStream label="Install output" items={entriesOf(5)} hasToolbar={false} hasTimestamps={false} data-testid="install" />;
}
```

### Nothing logged yet

```tsx
import { LogStream } from '@liulidesign/core/LogStream';

/** Nothing logged yet. */
export function Empty() {
  return <LogStream label="Deploy output" items={[]} data-testid="deploy" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `items` (required) | `readonly LogEntry[]` |  | The lines, oldest first; append to grow the log. |
| `label` (required) | `string` |  | Names the log for assistive tech: "Build output". |
| `hasTimestamps` | `boolean` | `true` | Each line starts with its time of day, to the millisecond. |
| `hasToolbar` | `boolean` | `true` | The level toggles, search and pause above the log. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the root; the list gets `<testid>-list`, each line `<testid>-<id>`, the controls `<testid>-levels`, `-search` and `-pause`. |

## LogEntry props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `id` (required) | `string` |  | Stable across appends; keys the row. |
| `time` (required) | `number` |  | When it was logged, in epoch ms. |
| `level` (required) | `LogLevel` |  |  |
| `text` (required) | `string` |  | One line; ANSI colour codes in it are drawn in the theme's colours. |
| `source` | `string` |  | What wrote it: a service, a step, a file. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| root | `<view>` | yes | The toolbar over the log. |
| toolbar | `<view>` | no | With `hasToolbar`: the level toggles, the search and pause. |
| search | `<SearchField>` | no | Keeps the lines that contain its text; takes the toolbar's spare width. |
| frame | `<view>` | yes | A sunken well holding the list and the button back to the latest line. |
| list | `<list>` | yes | The lines, drawn only while in view. |
| row | `<text>` | yes | One line; a warning or an error tints it. |
| time | `<span>` | no | With `hasTimestamps`: the time of day to the millisecond, on the 24-hour clock. |
| level | `<span>` | yes | DEBUG, INFO, WARN or ERROR, in the level's colour. |
| source | `<span>` | no | What wrote the line, in brackets. |
| text | `<span>` | yes | The line, in the colours its ANSI codes ask for. |
| match | `<span>` | no | Where the search matches, on the accent tint. |
| empty | `<text>` | no | "Nothing logged yet", or "No lines match" when the filters hide every line. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `logStreamRecipe` from `@liulidesign/core/LogStream/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--radius-control`.
- Colour roles it paints with, set by the theme pack: `accent`, `accent-soft`, `chart-5`, `danger`, `danger-soft`, `info`, `line`, `success`, `text`, `text-muted`, `warning`, `warning-soft`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Each line is named by its level in words, its time, its source and its text, so the colours are not the only sign of a level.
- The pause button's name says how many lines are waiting.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| line | `text` on `canvas` | 4.5:1 | 15.19:1 | 15.31:1 |
| time | `text-muted` on `canvas` | 4.5:1 | 5.50:1 | 7.33:1 |
| error level | `danger` on `danger-soft` | 4.5:1 | 4.53:1 | 4.77:1 |
| warning level | `warning` on `warning-soft` | 4.5:1 | 4.84:1 | 6.70:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Give each entry an `id` that stays the same as lines are appended.
- Do: Cap a log that runs for hours: drop the oldest entries past a few thousand.
- Don't: Use it for a conversation or a feed; a log is for lines a program writes.

## Limits

- Search matches plain text, case ignored; it takes no patterns.
- ANSI background colours, underline and 256-colour codes draw in the default look.
- A line wraps at the box's width; it never scrolls sideways.

Related: Code, JumpToLatest, SearchField.
