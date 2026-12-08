<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# Progress

How much of a task is done, as a bar or a ring, or a spinner while the amount is unknown. Status: preview.

```ts
import { Progress, Spinner } from '@liulidesign/core/Progress';
```

Progress shows a task that runs for a while: an upload, an export, storage used. Without `value` a bar draws marching dashes to say the task is running, and a ring spins. A transfer gives the latest value of its streaming `useAction` as `progress` in place of `value`. `shape="ring"` is for a tile or the end of a row where a bar has no room, with the app's words in its middle at `md` and `lg`; marks and a drawn label are the bar's. Spinner, from the same import, is the small form for a wait inside a control or a list, and the mark an unknown ring turns. Several rings read together are a GaugeChart with `variant="rings"`. Both are drawn from plain views and vectors, so they look the same on every OS.

## Examples

### An amount the app words

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Progress } from '@liulidesign/core/Progress';

/** The app words the amount; Liuli formats no numbers. */
export function Determinate() {
  const sent = useLocal(3);
  return (
    <view className="gap-3">
      <Progress label="Uploading photos" value={sent.value} max={8} valueLabel={`${sent.value} of 8`} data-testid="upload" />
      <Button
        label="Send one more"
        size="sm"
        width="content"
        isDisabled={sent.value === 8}
        onClick={() => sent.set(sent.value + 1)}
        data-testid="more"
      />
    </view>
  );
}
```

### Running, amount unknown

```tsx
import { Progress } from '@liulidesign/core/Progress';

export function Indeterminate() {
  return <Progress label="Preparing the export" data-testid="export" />;
}
```

### A transfer, as it streams

```tsx
import { useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Progress, type TransferProgress } from '@liulidesign/core/Progress';

const yields: readonly (TransferProgress | null)[] = [
  null,
  { loaded: 1_200_000 },
  { loaded: 0, total: 10_000_000, fraction: 0 },
  { loaded: 3_100_000, total: 10_000_000, fraction: 0.31 },
  { loaded: 10_000_000, total: 10_000_000, fraction: 1 },
];
const megabytes = (bytes: number) => (bytes / 1_000_000).toFixed(1);

/** A transfer's progress as it streams: `progress={download.data}`, unknown until a size is known. */
export function Transfer() {
  const step = useLocal(3);
  const value = yields[step.value];
  const words = value?.total === undefined ? undefined : `${megabytes(value.loaded)} of ${megabytes(value.total)} MB`;
  return (
    <view className="gap-3">
      <Progress label="Downloading the map" progress={value} valueLabel={words} data-testid="download" />
      <Button
        label="Next value"
        size="sm"
        width="content"
        onClick={() => step.set((step.value + 1) % yields.length)}
        data-testid="next-value"
      />
    </view>
  );
}
```

### Thin, under its own heading

```tsx
import { Progress } from '@liulidesign/core/Progress';

/** A thin bar under a heading that already says what is happening. */
export function Compact() {
  return (
    <view className="gap-2">
      <text className="text-footnote font-medium text-text">Storage</text>
      <Progress label="Storage used" isLabelHidden size="sm" value={72} valueLabel="7.2 of 10 GB" data-testid="storage" />
    </view>
  );
}
```

### Spinner sizes

```tsx
import { Spinner } from '@liulidesign/core/Progress';

export function Spinners() {
  return (
    <view className="flex-row items-center gap-4">
      <Spinner label="Loading" isLabelHidden size="sm" />
      <Spinner label="Loading messages" isLabelHidden data-testid="spinner" />
      <Spinner label="Loading" isLabelHidden size="lg" />
    </view>
  );
}
```

### A spinner that says what is loading

```tsx
import { Spinner } from '@liulidesign/core/Progress';

/** A whole panel that is loading says what, under the ring. */
export function LoadingMessage() {
  return (
    <view className="items-center py-6">
      <Spinner label="Loading your notes" size="lg" data-testid="loading-notes" />
    </view>
  );
}
```

### Meters in a tone

```tsx
import { Progress } from '@liulidesign/core/Progress';

/** Meters: the fill says how the amount stands, and the words say it too. */
export function Tones() {
  return (
    <view className="gap-4">
      <Progress label="Monthly goal" value={100} valueLabel="Reached" tone="success" data-testid="tone-goal" />
      <Progress label="Storage" value={86} valueLabel="43 of 50 GB, nearly full" tone="warning" data-testid="tone-storage" />
      <Progress label="Data plan" value={100} valueLabel="Over by 1.2 GB" tone="danger" data-testid="tone-plan" />
    </view>
  );
}
```

### A spinner over media, and a quiet one

```tsx
import { Spinner } from '@liulidesign/core/Progress';

/** Over a picture that is still loading, and beside quiet text. */
export function SpinnerTones() {
  return (
    <view className="gap-3">
      <view className="h-36 items-center justify-center rounded-container bg-media">
        <Spinner label="Loading the video" isLabelHidden size="xl" tone="on-media" data-testid="on-media" />
      </view>
      <view className="flex-row items-center gap-2">
        <Spinner label="Checking for updates" isLabelHidden size="sm" tone="muted" data-testid="quiet" />
        <text className="text-footnote text-muted">Checking for updates</text>
      </view>
    </view>
  );
}
```

### A ring on a tile

```tsx
import { Progress } from '@liulidesign/core/Progress';

/** A ring with a goal on a tile: the app's words in its middle. */
export function Ring() {
  return (
    <view className="flex-row items-center gap-4">
      <Progress shape="ring" label="Steps today" value={7200} max={10000} valueLabel="72%" size="lg" data-testid="ring-steps" />
      <view className="shrink min-w-0 gap-0.5">
        <text className="text-body font-medium text-text">7,200 steps</text>
        <text className="text-footnote text-muted">2,800 to your goal of 10,000</text>
      </view>
    </view>
  );
}
```

### Rings at the end of rows

```tsx
import { Item, ItemList } from '@liulidesign/core/Item';
import { Progress } from '@liulidesign/core/Progress';

/** Small rings at the end of rows, where a bar has no room; without a value one spins. */
export function RingInRows() {
  return (
    <ItemList label="Uploads">
      <Item label="Harbour at dawn.jpg" description="4.2 MB" endContent={<Progress shape="ring" label="Uploading Harbour at dawn.jpg" value={64} valueLabel="64%" size="sm" data-testid="ring-row" />} />
      <Item label="Market stalls.jpg" description="3.1 MB" endContent={<Progress shape="ring" label="Uploading Market stalls.jpg" size="sm" data-testid="ring-waiting" />} />
      <Item label="Tram 28.jpg" description="5.6 MB" endContent={<Progress shape="ring" label="Uploaded Tram 28.jpg" value={100} valueLabel="Done" size="sm" tone="success" />} />
    </ItemList>
  );
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `value` | `number` |  | The amount done, from 0 to `max`. Leave it out while the amount is unknown. |
| `max` | `number` | `100` |  |
| `progress` | `TransferProgress \| null` |  | A transfer's latest progress, such as a streaming `useAction(...).value`: determinate while it has a `fraction`, unknown while it has none or is `null` before the first value. The accessible value is in bytes when the total is known. |
| `label` (required) | `string` |  | The accessible name: what is in progress ("Uploading photos"). A bar draws it above the track; a ring does not. |
| `valueLabel` | `string` |  | The amount as the app words it ("3 of 8 files"): read in place of a percentage, drawn after a bar's label and in a ring's middle at `md` and `lg`. |
| `tone` | `ProgressTone` | `'accent'` | The fill's colour, for a meter: storage, a quota, a goal. Say the state in `valueLabel` too. |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the element that reports the progress. |
| `shape` | `"bar" \| "ring"` | `'bar'` | A ring: for a tile, a row or a button where a bar has no room. |
| `isLabelHidden` | `boolean` | `false` | Hides the label row; `label` stays the name. |
| `size` | `"lg" \| "md" \| "sm"` | `'md'` | The track's thickness; a ring is 24, 48 or 80 px. 24, 48 or 80 px; `sm` has no room for words. |
| `marks` | `readonly ProgressMark[]` |  | Fixed points on a bar with a known amount, in increasing order; they show whether the fill has passed them or not. |

- `value` + `max` | `progress`: props from one side only.

## Spinner props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `label` (required) | `string` |  | The accessible name: what is loading, drawn under the ring unless `isLabelHidden`. |
| `isLabelHidden` | `boolean` | `false` | Draws the ring alone, the label read only: for a spinner inside a control or a row. Leave the label shown for a page, a panel or a list that has room to say what. |
| `size` | `SpinnerSize` | `'md'` | 16, 24, 32 or 48 px; `xl` for a whole page or a media frame that is loading. |
| `tone` | `SpinnerTone` | `'accent'` |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  |  |

## ProgressMark props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `value` (required) | `number` |  | Where, on the same scale as `value`. |
| `label` | `string` |  | Drawn under the mark and read after the bar's value: "Goal", "Free tier". |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| header | `<view>` | no | The label row: `label`, then `valueLabel`; hidden from assistive tech, since the bar carries both. |
| track | `<view>` | yes | The bar itself, and the element assistive tech reports as a progress bar. |
| fill | `<view>` | yes | The amount done, as a share of the track width. |
| dashes | `<view>` | no | While the amount is unknown: whole dashes half a dash apart, a pattern no amount draws; three track heights long, at most 12, longer on a wide track. |
| ring | `<view>` | no | A ring: the track, and the arc from twelve o'clock, clockwise; while the amount is unknown, Spinner's turning mark. |
| ringValue | `<text>` | no | `valueLabel` in a ring's middle, at `md` and `lg`; beside the ring once it outgrows the middle. |
| spinner | `<view>` | no | Spinner's spinning arc. |
| loading | `<view>` | no | A Spinner with its label shown: the ring over its label, centred; the words are drawn only, the name is read once. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- `className` on Spinner: classes merged after the recipe's, so they win.
- The recipe, `progressRecipe` from `@liulidesign/core/Progress/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--text-callout`, `--animate-progress-march`, `--animate-progress-march-rtl`.
- Colour roles it paints with, set by the theme pack: `accent`, `danger-mark`, `line`, `on-media`, `success-mark`, `surface-raised`, `text`, `text-muted`, `warning-mark`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- Role progressbar, named by `label`. With `value` it reports the value, 0 and `max`; `valueLabel` is read in place of a percentage.
- Without `value` it reports no value, which assistive tech reads as busy.
- Dashes mean the task is running and its amount is unknown; they march one period per 1.3 s in the reading direction.
- With reduced motion the same dashes stand still; the spin stops and the arc stays drawn.
- Spinner is a progressbar named by its `label`, with nothing drawn but the arc.
- A ring's words are not read twice: the ring already carries them.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| fill against the track | `accent` on `text/10` over `surface` | 3:1 | 4.62:1 | 4.75:1 |
| fill and spinner on a card | `accent` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| spinner over media | `on-media` on `media` | 3:1 | 7.94:1 | 7.94:1 |
| muted spinner | `text-muted` on `surface` | 3:1 | 5.89:1 | 6.64:1 |
| a spinner's shown label | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| success fill | `success-mark` on `surface` | 3:1 | 3.71:1 | 7.61:1 |
| warning fill | `warning-mark` on `surface` | 3:1 | 3.70:1 | 8.18:1 |
| danger fill | `danger-mark` on `surface` | 3:1 | 3.70:1 | 5.42:1 |
| label | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |
| value | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |
| a ring's words | `text` on `surface` | 4.5:1 | 16.26:1 | 13.87:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Name what is in progress in `label`: "Uploading photos", not "Progress".
- Do: Pass `valueLabel` in the app's own words and units; Liuli formats no numbers.
- Do: Use Spinner for waits under a few seconds, and Progress when the amount is known or the wait is long.
- Do: Use a ring at the end of a row or on a tile; keep its `valueLabel` to a figure or a short word, as it moves beside the ring at large text.
- Don't: Show a Progress and a Spinner for the same task.
- Don't: Use Progress as a gauge the user sets; that is a slider.
- Don't: Use a ring where a bar fits; a bar is easier to compare and to read.
- Don't: Put a Spinner inside a Button; Button has its own loading state.

## Limits

- A ring's arc jumps to a new value; it does not sweep there.

Related: Button, Stat.
