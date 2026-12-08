<!-- Generated from the doc file by scripts/generate.mjs; do not edit. -->

# FunnelChart

Stages that narrow in order, with the share kept from one to the next. Status: preview.

```ts
import { FunnelChart } from '@liulidesign/charts/FunnelChart';
```

FunnelChart shows how many reach each stage of a process: views to purchases, applicants to hires. Each stage is a centred bar as wide as its count against the widest, its name and count above it; between two stages a faint neck narrows from one width to the next, with the share kept written on it. With `onChange` each stage is a button, and the others step back while one is chosen.

## Examples

### A checkout, a stage chosen by a press

```tsx
import { useLocal } from '@lingxia/view';
import { FunnelChart } from '@liulidesign/charts/FunnelChart';

const checkout = [
  { stage: 'Viewed a product', people: 12400 },
  { stage: 'Added to cart', people: 4300 },
  { stage: 'Started checkout', people: 2600 },
  { stage: 'Paid', people: 1900 },
];

/** From a look to a purchase: each stage's count, and the share kept from one to the next. */
export function Checkout() {
  const stage = useLocal<string | null>(null);
  return <FunnelChart rows={checkout} x="stage" y="people" label="People at each checkout stage" title="Checkout" description="This week" bind={stage} data-testid="checkout" />;
}
```

### A hiring round, smaller, in the second colour

```tsx
import { FunnelChart } from '@liulidesign/charts/FunnelChart';

const hiring = [
  { stage: 'Applied', people: 320 }, { stage: 'Screened', people: 96 }, { stage: 'Interviewed', people: 31 }, { stage: 'Offered', people: 8 }, { stage: 'Hired', people: 6 },
];

/** A hiring round in the second colour, smaller. */
export function Hiring() {
  return <FunnelChart rows={hiring} x="stage" y="people" label="Candidates at each hiring stage" title="Hiring" color={2} size="sm" data-testid="hiring" />;
}
```

## Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `title` | `string` |  | The heading above the plot, and the chart's accessible name unless `label` says more. |
| `label` | `string` |  | The chart's accessible name: what it shows ("Revenue by month"). Defaults to `title`. |
| `rows` (required) | `readonly Row[]` |  | One row per stage, in order: visits, sign-ups, purchases. |
| `x` (required) | `ChartCategoryField<Row>` |  | The field that names each stage. |
| `y` (required) | `ChartNumberField<Row>` |  | The field of each stage's count. |
| `keyField` | `ChartCategoryField<Row>` |  | The key field for `value`. By default `x`. |
| `description` | `string` |  |  |
| `formatValue` | `((value: number) => string)` |  | Turns a count into words. By default the number as the page's language writes it. |
| `summarize` | `ChartSummarize` |  |  |
| `color` | `ChartColor` | `1` |  |
| `value` | `string \| null` |  | The chosen stage's key: the rest step back. |
| `onChange` | `((key: string \| null) => void)` |  | Makes each stage a button; runs with its key, or `null` when the chosen one is pressed again. |
| `defaultValue` | `string \| null` |  |  |
| `bind` | `Local<string \| null>` |  |  |
| `size` | `ChartSize` | `'md'` |  |
| `isLoading` | `boolean` | `false` |  |
| `error` | `string` |  |  |
| `emptyLabel` | `string` |  |  |
| `emptyHint` | `string` |  |  |
| `onRetry` | `(() => void)` |  |  |
| `retryLabel` | `string` |  |  |
| `className` | `string` |  |  |
| `data-testid` | `string` |  | On the chart; a stage is `<id>-stage-<key>`. |

## Anatomy

| Part | Element | Required | Description |
| --- | --- | --- | --- |
| stages | `<view>` | yes | The stages from first to last; a list for assistive tech when they cannot be pressed. |
| stage | `<view>` | yes | One stage: its head and its bar, and the neck to the next. With `onChange` it is a button. |
| head | `<view>` | no | The stage's name and count over its bar; the smallest size has none. |
| bar | `<view>` | yes | A centred bar as wide as the stage's count against the widest. |
| step | `<view>` | no | Between two stages: the neck from one width to the next, and the share kept. |

## What an app may override

- `className`: classes merged after the recipe's, so they win.
- The recipe, `funnelChartRecipe` from `@liulidesign/charts/FunnelChart/recipe`: the classes of each part, to style an element of your own to match. The component does not read a changed copy.
- Scale tokens it reads, set in the app's stylesheet under `@theme`: `--text-caption`, `--text-footnote`, `--radius-control`, `--radius-segment`.
- Colour roles it paints with, set by the theme pack: `focus`, `text`, `text-muted`.

## Accessibility

- Pattern: none.
- Name: label.
- Description: none.
- States: pressed (from value); busy (from isLoading).
- Tab: Moves through the stages when they are buttons.
- Enter or Space: Chooses the stage, or lets it go.
- Each stage is read with its count, its share of the stage before, and its share of the first.
- The summary reads the share of the first stage that reaches the last, and where the most is lost.

| Contrast | Pair | Minimum | Light | Dark |
| --- | --- | --- | --- | --- |
| bars | `chart-1` on `surface` | 3:1 | 5.62:1 | 6.19:1 |
| counts and shares | `text-muted` on `surface` | 4.5:1 | 5.89:1 | 6.64:1 |

Ratios are computed from @lingxia/view/theme and rounded down.

## Guidance

- Do: Use it for a process people move through in order, where each stage holds a part of the one before.
- Do: Keep it to two to seven stages.
- Don't: Use it for categories with no order; use a BarChart.
- Don't: Use it when people branch between stages; use a SankeyChart.

## Limits

- A stage with a negative count is left out; a missing one (`NaN`) keeps its place as a gap, read by its name alone.

Related: Chart, BarChart, SankeyChart.
